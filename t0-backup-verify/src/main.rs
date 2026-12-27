//! 知师 ZHISHI · T0 门禁：跨设备备份与恢复的真实验证
//!
//! 这个工程不是演示，是**门禁**。它跑不通，就不该开始写业务界面。
//!
//! 覆盖：
//!   T01 设备 A 初始化（MK → DPAPI → DBK → SQLCipher 建库 + 真实 P0 schema）
//!   T02 业务数据播种 + 附件加密落盘
//!   T03 本机自动备份（无口令；并证明它不可跨设备）
//!   T04 导出外部迁移包（口令 + Argon2id + sqlcipher_export）
//!   T05 验证导出捕获了 WAL 中未 checkpoint 的数据
//!   T06 模拟旧机彻底损坏（删除 A 全目录）
//!   T07 错误口令恢复必须失败，且不破坏目标机已有数据
//!   T08 正确口令恢复 → atomic replace
//!   T09 恢复后可读、可写、跨表关系完整
//!   T10 附件解密后与原文 SHA-256 一致
//!   T11 负载被篡改一字节 → 校验拦截，目标库不受影响
//!   T12 恢复中断（两个故障点）→ 目标库仍可用
//!   T13 加密有效性：库文件与附件密文内搜不到明文姓名
//!   T14 包版本过高 → 明确拒绝（向前兼容策略）
//!   T15 Argon2id 在本机的实际耗时
//!
//! 运行：cargo run --release

mod backup;
mod crypto;
mod db;
mod fsutil;
mod keystore;

use backup::{export_package, restore, ExportInput, FaultPoint};
use crypto::{argon2id, hkdf, sha256_hex, Argon2Params, KEY_LEN};
use fsutil::contains_bytes;
use keystore::KeyStore;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::Instant;

const PASSWORD: &str = "ZhiShi-T0-Passw0rd-2026";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Pass,
    Fail,
    Skip,
}

struct Rec {
    id: &'static str,
    name: &'static str,
    status: Status,
    detail: String,
}

impl Rec {
    fn pass(id: &'static str, name: &'static str, detail: impl Into<String>) -> Self {
        Self { id, name, status: Status::Pass, detail: detail.into() }
    }
    fn fail(id: &'static str, name: &'static str, detail: impl Into<String>) -> Self {
        Self { id, name, status: Status::Fail, detail: detail.into() }
    }
}

fn truncate(s: &str, n: usize) -> String {
    let v: Vec<char> = s.chars().collect();
    if v.len() <= n {
        s.to_string()
    } else {
        v[..n].iter().collect::<String>() + "…"
    }
}

/// 关键步骤：失败即中止（后续步骤依赖它），并保留已完成记录
macro_rules! must {
    ($recs:expr, $id:expr, $name:expr, $body:expr) => {{
        let __r: Result<_, String> = $body;
        match __r {
            Ok((v, d)) => {
                $recs.push(Rec::pass($id, $name, d));
                v
            }
            Err(e) => {
                $recs.push(Rec::fail($id, $name, e.clone()));
                return Err(format!("{} 中止：{}", $id, e));
            }
        }
    }};
}

/// 期望失败的用例：必须报错，且错误原因要能对上
macro_rules! expect_err {
    ($recs:expr, $id:expr, $name:expr, $needle:expr, $body:expr) => {{
        let detail = match $body {
            Err(e) => {
                if e.to_lowercase().contains(&$needle.to_lowercase()) {
                    Some(Rec::pass(
                        $id,
                        $name,
                        format!("按预期拒绝 → {}", truncate(&e, 100)),
                    ))
                } else {
                    Some(Rec::fail(
                        $id,
                        $name,
                        format!("确实失败了，但原因不符（期望含「{}」）: {}", $needle, truncate(&e, 90)),
                    ))
                }
            }
            Ok(_) => Some(Rec::fail($id, $name, "本应失败，却成功了 —— 这是严重缺陷")),
        };
        if let Some(r) = detail {
            $recs.push(r);
        }
    }};
}

/// 断言式记录：条件不成立记为失败
macro_rules! assert_rec {
    ($recs:expr, $id:expr, $name:expr, $cond:expr, $ok_detail:expr, $bad_detail:expr) => {{
        if $cond {
            $recs.push(Rec::pass($id, $name, $ok_detail));
        } else {
            $recs.push(Rec::fail($id, $name, $bad_detail));
        }
    }};
}

fn main() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("run");
    if base.exists() {
        let _ = std::fs::remove_dir_all(&base);
    }
    if let Err(e) = std::fs::create_dir_all(&base) {
        eprintln!("无法创建运行目录 {}: {e}", base.display());
        std::process::exit(2);
    }

    println!();
    println!("╔══════════════════════════════════════════════════════════════════════════╗");
    println!("║  知师 ZHISHI · T0 门禁：跨设备备份与恢复                                  ║");
    println!("║  t0-backup-verify v{}                                            ║", env!("CARGO_PKG_VERSION"));
    println!("╚══════════════════════════════════════════════════════════════════════════╝");
    println!("  运行目录：{}", base.display());
    println!("  开始时间：{}", backup::iso8601_now());
    println!();

    let mut recs: Vec<Rec> = Vec::new();
    let outcome = run(&base, &mut recs);
    let ok = report(&base, &recs, &outcome);
    std::process::exit(if ok { 0 } else { 1 });
}

fn run(base: &Path, recs: &mut Vec<Rec>) -> Result<(), String> {
    let a_dir = base.join("A");           // 电脑 A
    let pkg_dir = base.join("pkg");       // 外部迁移包
    let b_dir = base.join("B");           // 电脑 B（全新设备）

    // ================= T01 设备 A 初始化 =================
    let ks_a = KeyStore::new(&a_dir);
    let mk_a = must!(recs, "T01a", "设备 A 生成主密钥 MK（DPAPI 保护）", {
        let t = Instant::now();
        ks_a.load_or_create()
            .map(|k| (k, format!("{:?}，耗时 {} ms", ks_a.protection, t.elapsed().as_millis())))
    });
    let mk_file = std::fs::read(a_dir.join("device.mk")).map_err(|e| e.to_string())?;

    let dbk_a: [u8; KEY_LEN] = hkdf(&mk_a, b"zhishi-device-v1", b"zhishi/db/v1");
    let db_a = a_dir.join("data.db");

    let cipher_ver = must!(recs, "T01b", "SQLCipher 建库并执行真实 P0 schema", {
        let conn = db::open_encrypted(&db_a, &dbk_a)?;
        db::apply_schema(&conn)?;
        let cv = db::cipher_version(&conn);
        let sv = db::sqlite_version(&conn);
        let n = db::table_count(&conn)?;
        let fk = db::fk_violations(&conn)?;
        if fk != 0 {
            return Err(format!("外键违规 {fk} 处"));
        }
        Ok::<(String, String), String>((
            cv.clone(),
            format!("{cv} / SQLite {sv} / {n} 张表 / FK 干净 / 库文件 {} 字节", fssize::len(&db_a)),
        ))
    });

    // ================= T02 播种 + 附件 =================
    let mut att_plain: Vec<u8> = Vec::new();
    att_plain.extend_from_slice(b"ZHISHI-T0-ATTACHMENT\n");
    att_plain.extend_from_slice(&crypto::random_bytes(65_536));
    att_plain.extend_from_slice("\n学生：张三\n实验：氧气的实验室制法\n".as_bytes());
    let att_sha = sha256_hex(&att_plain);
    let att_devkey = hkdf(&mk_a, b"zhishi-device-v1", b"zhishi/att/v1");

    must!(recs, "T02", "播种教师/班级/学生/教案/公开课 + 附件加密落盘", {
        let conn = db::open_encrypted(&db_a, &dbk_a)?;
        let (_stu, _lesson) = db::seed(&conn, &att_sha, att_plain.len() as i64)?;
        let stats = db::table_stats(&conn)?;
        drop(conn);

        let blob = crypto::seal(&att_devkey, &att_plain)?;
        let att_dir = a_dir.join("attachments");
        std::fs::create_dir_all(&att_dir).map_err(|e| e.to_string())?;
        std::fs::write(att_dir.join(format!("{att_sha}.bin")), &blob)
            .map_err(|e| format!("写附件密文失败: {e}"))?;
        if contains_bytes(&blob, "张三") {
            return Err("附件密文中出现明文姓名 —— 加密未真正生效".into());
        }

        Ok((
            (),
            format!(
                "附件明文 {} 字节 → 密文 {} 字节；{}；密文中无明文姓名",
                att_plain.len(),
                blob.len(),
                stats.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
            ),
        ))
    });

    // ================= T03 本机自动备份 =================
    let local_backup = a_dir.join("auto-backup").join("local-20261125.db");
    must!(recs, "T03", "本机自动备份（无口令，checkpoint + 复制）", {
        let conn = db::open_encrypted(&db_a, &dbk_a)?;
        db::checkpoint(&conn)?;
        let n_before: i64 = conn
            .query_row("SELECT count(*) FROM students", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        drop(conn);
        std::fs::create_dir_all(local_backup.parent().unwrap()).map_err(|e| e.to_string())?;
        fsutil::copy_synced(&db_a, &local_backup).map_err(|e| format!("复制失败: {e}"))?;
        let c2 = db::open_encrypted(&local_backup, &dbk_a)?;
        let n_after: i64 = c2
            .query_row("SELECT count(*) FROM students", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if n_before != n_after {
            return Err("备份副本行数与源库不一致".into());
        }
        Ok(((), format!("{} 字节，students={n_after} 行一致，未要求输入口令", fssize::len(&local_backup))))
    });

    // 本质检：本机备份不可跨设备（用一台"新设备"的 MK 打不开）
    let probe_dir = base.join("probe-device");
    let ks_probe = KeyStore::new(&probe_dir);
    let mk_probe = ks_probe.load_or_create().map_err(|e| e)?;
    let dbk_probe = hkdf(&mk_probe, b"zhishi-device-v1", b"zhishi/db/v1");
    assert_rec!(
        recs,
        "T03b",
        "本机自动备份不能跨设备（这就是必须双通道的原因）",
        db::open_encrypted(&local_backup, &dbk_probe).is_err(),
        "另一台设备的密钥打不开本机备份 → 结论成立",
        "另一台设备竟能打开本机备份 → 设备密钥未生效，严重缺陷"
    );

    // ================= T04 导出外部迁移包 =================
    // 先在 WAL 里留一条不 checkpoint 的记录，用来验证 export 是否捕获 WAL
    must!(recs, "T04a", "写入仅存在于 WAL 的记录（不 checkpoint）", {
        let conn = db::open_encrypted(&db_a, &dbk_a)?;
        conn.execute(
            "INSERT INTO app_meta (key,value,updated_at) VALUES ('wal_probe','only-in-wal','2026-11-25T00:00:00Z')",
            [],
        )
        .map_err(|e| format!("写 WAL 探针失败: {e}"))?;
        let page_count: i64 = conn
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap_or(-1);
        Ok(((), format!("app_meta.wal_probe 已写入，page_count={page_count}（未强制落盘）")))
    });

    let params = Argon2Params::default();
    let exp = must!(recs, "T04", "用恢复口令导出口令保护的迁移包", {
        let conn = db::open_encrypted(&db_a, &dbk_a)?;
        let out = export_package(ExportInput {
            conn: &conn,
            pkg_dir: &pkg_dir,
            password: PASSWORD,
            schema_version: "1.2.2",
            attachments: &[("a1".to_string(), att_plain.clone())],
            params,
        })?;
        let d = format!(
            "总耗时 {} ms（Argon2id {} ms）／库负载 {} 字节／附件 {} 个／schema {}",
            out.elapsed_ms,
            out.argon2_ms,
            out.manifest.db.size,
            out.manifest.attachments.len(),
            out.manifest.schema_version
        );
        Ok((out, d))
    });
    let argon2_single_ms = exp.argon2_ms;

    must!(recs, "T05", "导出库确实捕获了 WAL 中未 checkpoint 的数据", {
        let dek = exp.dek;
        let c = db::open_encrypted(&pkg_dir.join(&exp.manifest.db.file), &dek)?;
        let v: String = c
            .query_row("SELECT value FROM app_meta WHERE key='wal_probe'", [], |r| r.get(0))
            .map_err(|e| format!("导出库里找不到 WAL 探针（export 未覆盖 WAL）: {e}"))?;
        let n = db::table_count(&c)?;
        Ok(((), format!("wal_probe={v}，导出库 {n} 张表（sqlcipher_export 读到了 WAL 内容）")))
    });

    // ================= T06 模拟旧机彻底损坏 =================
    must!(recs, "T06", "删除设备 A 全部数据（模拟旧电脑损坏/丢失）", {
        let before = fssize::len(&db_a) + mk_file.len() as u64;
        std::fs::remove_dir_all(&a_dir).map_err(|e| format!("删除失败: {e}"))?;
        if a_dir.exists() {
            return Err("A 目录仍存在".into());
        }
        Ok(((), format!("A 目录（含 device.mk 与 data.db，共 {before} 字节）已删除；只剩迁移包")))
    });

    // ================= T07 新设备初始化 + 错误口令 =================
    let ks_b = KeyStore::new(&b_dir);
    let mk_b = must!(recs, "T07a", "设备 B 初始化（全新设备，自己的 MK）", {
        let k = ks_b.load_or_create()?;
        Ok((k, format!("{:?}", ks_b.protection)))
    });
    let dbk_b: [u8; KEY_LEN] = hkdf(&mk_b, b"zhishi-device-v1", b"zhishi/db/v1");
    let db_b = b_dir.join("data.db");

    must!(recs, "T07b", "设备 B 上已存在旧数据（用于验证恢复不破坏它）", {
        let c = db::open_encrypted(&db_b, &dbk_b)?;
        db::apply_schema(&c)?;
        c.execute(
            "INSERT INTO app_meta (key,value,updated_at) VALUES ('b_old_marker','设备B原有数据','2026-11-25T00:00:00Z')",
            [],
        )
        .map_err(|e| e.to_string())?;
        drop(c);
        Ok(((), format!("B 已有库 {} 字节，含 b_old_marker", fssize::len(&db_b))))
    });
    let b_before = std::fs::read(&db_b).map_err(|e| e.to_string())?;

    expect_err!(recs, "T07c", "错误口令恢复必须失败", "口令错误", {
        restore(&pkg_dir, "wrong-password-123", &db_b, &b_dir.join("attachments"), &dbk_b, None)
    });

    assert_rec!(
        recs,
        "T07d",
        "错误口令失败后，B 的原库一个字节都没变",
        std::fs::read(&db_b).map(|b| b == b_before).unwrap_or(false),
        "原库哈希与字节完全一致，未被覆盖",
        "原库被改动了 —— 失败路径破坏了既有数据，严重缺陷"
    );

    // ================= T08 正确口令恢复 =================
    let rest = must!(recs, "T08", "正确口令恢复到设备 B（原子替换）", {
        let out = restore(
            &pkg_dir,
            PASSWORD,
            &db_b,
            &b_dir.join("attachments"),
            &dbk_b,
            None,
        )?;
        let d = format!(
            "{} ms／{tables} 张表／integrity={integrity}／附件 {n} 个",
            out.elapsed_ms,
            tables = out.tables,
            integrity = out.integrity,
            n = out.attachments
        );
        Ok((out, d))
    });
    let restore_ms = rest.elapsed_ms;

    assert_rec!(
        recs,
        "T08b",
        "恢复是整库替换：B 的旧标记消失，A 的数据到位",
        {
            let c = db::open_encrypted(&db_b, &dbk_b).ok();
            c.map(|c| {
                let old: i64 = c
                    .query_row("SELECT count(*) FROM app_meta WHERE key='b_old_marker'", [], |r| r.get(0))
                    .unwrap_or(9);
                let new: i64 = c
                    .query_row("SELECT count(*) FROM app_meta WHERE key='install_id'", [], |r| r.get(0))
                    .unwrap_or(0);
                old == 0 && new == 1
            })
            .unwrap_or(false)
        },
        "旧标记已清除，A 的 install_id 已就位（符合整库恢复语义）",
        "恢复语义不符：旧数据残留或新数据缺失"
    );

    // ================= T09 恢复后可读写 + 关系完整 =================
    must!(recs, "T09", "恢复后可查询、可继续写入、跨表关系完整", {
        let c = db::open_encrypted(&db_b, &dbk_b)?;
        let rel = db::verify_relations(&c)?;
        let v: String = c
            .query_row("SELECT value FROM app_meta WHERE key='wal_probe'", [], |r| r.get(0))
            .map_err(|e| format!("WAL 探针丢失: {e}"))?;
        c.execute(
            "INSERT INTO lessons (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,\
             status,visibility,row_version,created_at,updated_at) \
             VALUES ('l_new','t1','personal','t1','t1','恢复后新写教案','sub_chem','draft','private',1,\
             '2026-11-25T01:00:00Z','2026-11-25T01:00:00Z')",
            [],
        )
        .map_err(|e| format!("恢复后写入失败（库可能只读/损坏）: {e}"))?;
        let n: i64 = c
            .query_row("SELECT count(*) FROM lessons", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let chk = db::integrity_ok(&c)?;
        Ok(((), format!("{rel}；wal_probe={v}；写入后 lessons={n} 行；integrity={chk}")))
    });

    // ================= T10 附件一致性 =================
    must!(recs, "T10", "附件解密后与原文 SHA-256 一致", {
        let p = b_dir.join("attachments").join(format!("{att_sha}.bin"));
        let got = std::fs::read(&p).map_err(|e| format!("附件未找到: {e}"))?;
        let got_sha = sha256_hex(&got);
        if got != att_plain {
            return Err(format!(
                "附件内容不一致：期望 {} 字节，实得 {} 字节",
                att_plain.len(),
                got.len()
            ));
        }
        let leaked = contains_bytes(&got, "张三");
        Ok((
            (),
            format!("{got_sha:.16}… 与源一致（{} 字节）；解密后含姓名={leaked}", got.len()),
        ))
    });

    // ================= T11 篡改检测 =================
    must!(recs, "T11", "负载被篡改一字节 → 必须拒绝恢复", {
        let bad_pkg = base.join("pkg-tampered");
        fsutil::copy_dir(&pkg_dir, &bad_pkg).map_err(|e| format!("复制包失败: {e}"))?;
        let target = bad_pkg.join(&exp.manifest.db.file);
        let mut bytes = std::fs::read(&target).map_err(|e| e.to_string())?;
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xFF;
        std::fs::write(&target, &bytes).map_err(|e| e.to_string())?;
        Ok((bad_pkg, format!("已翻转第 {mid} 字节")))
    });
    let b_before_tamper = std::fs::read(&db_b).map_err(|e| e.to_string())?;
    expect_err!(recs, "T11b", "篡改包被 SHA-256 校验拦截", "sha-256", {
        restore(&base.join("pkg-tampered"), PASSWORD, &db_b, &b_dir.join("attachments"), &dbk_b, None)
    });
    assert_rec!(
        recs,
        "T11c",
        "篡改包被拒后 B 的库未受影响",
        std::fs::read(&db_b).map(|b| b == b_before_tamper).unwrap_or(false),
        "库文件字节未变",
        "库文件被改动 —— 校验前置失效"
    );

    // ================= T12 恢复中断 =================
    for (id, name, fp) in [
        ("T12a", "故障注入：rekey 后中断", FaultPoint::AfterRekey),
        ("T12b", "故障注入：附件就位、提交前中断", FaultPoint::BeforeDbCommit),
    ] {
        let r = restore(&pkg_dir, PASSWORD, &db_b, &b_dir.join("attachments"), &dbk_b, Some(fp));
        assert_rec!(
            recs,
            id,
            name,
            r.is_err() && std::fs::read(&db_b).map(|b| b == b_before_tamper).unwrap_or(false),
            "按预期中止，目标库字节未变，仍可继续使用",
            format!("中止后目标库被改动或未报错：{:?}", r.err())
        );
    }
    must!(recs, "T12c", "中断之后库仍可正常打开与查询", {
        let c = db::open_encrypted(&db_b, &dbk_b)?;
        let n: i64 = c
            .query_row("SELECT count(*) FROM students", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let chk = db::integrity_ok(&c)?;
        Ok(((), format!("students={n}，integrity={chk}")))
    });

    // ================= T13 加密有效性 =================
    must!(recs, "T13", "库文件内搜不到明文学生姓名与课题", {
        let bytes = std::fs::read(&db_b).map_err(|e| e.to_string())?;
        let hits: Vec<&str> = ["张三", "李四", "王五", "氧气的实验室制法", "示例市第三中学"]
            .into_iter()
            .filter(|s| contains_bytes(&bytes, s))
            .collect();
        if !hits.is_empty() {
            return Err(format!(
                "加密库中出现明文：{hits:?} —— {cipher_ver} 未生效或存在明文旁路"
            ));
        }
        // 顺带确认 sqlite 文件头魔数也不应是明文 "SQLite format 3"
        let plain_hdr = contains_bytes(&bytes, "SQLite format 3");
        Ok((
            (),
            format!(
                "{} 字节内 5 个敏感串全部未命中；明文 SQLite 文件头={plain_hdr}",
                bytes.len()
            ),
        ))
    });

    // ================= T14 版本兼容 =================
    must!(recs, "T14", "构造高版本包并验证被明确拒绝", {
        let fut = base.join("pkg-future");
        fsutil::copy_dir(&pkg_dir, &fut).map_err(|e| e.to_string())?;
        let mp = backup::manifest_path(&fut);
        let mut m = backup::read_manifest(&fut)?;
        m.format_version = 99;
        std::fs::write(&mp, serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        Ok((fut, "format_version=99".to_string()))
    });
    expect_err!(recs, "T14b", "高版本包被拒（不会硬着头皮恢复）", "高于本程序支持", {
        backup::read_manifest(&base.join("pkg-future"))
    });

    // ================= T15 Argon2id 性能 =================
    must!(recs, "T15", "Argon2id 在本机的实际耗时（3 次取中位）", {
        let mut times = Vec::new();
        for _ in 0..3 {
            let salt = crypto::random_bytes(16);
            let t = Instant::now();
            let _ = argon2id(PASSWORD.as_bytes(), &salt, params)?;
            times.push(t.elapsed().as_millis());
        }
        times.sort_unstable();
        let median = times[1];
        let per_guess = median as f64 / 1000.0;
        let guesses_per_sec = 1.0 / per_guess;
        Ok((
            median,
            format!(
                "m={}MiB t={} p={} → {} ms（三次 {:?}）；单核约 {:.1} 次猜测/秒",
                params.m_cost / 1024,
                params.t_cost,
                params.p_cost,
                median,
                times,
                guesses_per_sec
            ),
        ))
    });
    let _ = argon2_single_ms;

    Ok(())
}

// ---------- 小工具 ----------
mod fssize {
    use std::path::Path;
    pub fn len(p: &Path) -> u64 {
        std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
    }
}

fn report(base: &Path, recs: &[Rec], outcome: &Result<(), String>) -> bool {
    println!("{:-<78}", "");
    for r in recs {
        let tag = match r.status {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Skip => "SKIP",
        };
        println!("{tag} {:<6} {:<40} {}", r.id, r.name, truncate(&r.detail, 120));
    }
    println!("{:-<78}", "");

    let pass = recs.iter().filter(|r| r.status == Status::Pass).count();
    let fail = recs.iter().filter(|r| r.status == Status::Fail).count();
    let all_ok = fail == 0 && outcome.is_ok();

    println!("合计 {} 项：通过 {}，失败 {}", recs.len(), pass, fail);
    if let Err(e) = outcome {
        println!("中止原因：{e}");
    }
    println!("RESULT={}", if all_ok { "PASS" } else { "FAIL" });
    println!();

    // 落一份机器可读结果，便于后续对比回归
    let json = json!({
        "generated_at": backup::iso8601_now(),
        "tool": "t0-backup-verify",
        "version": env!("CARGO_PKG_VERSION"),
        "result": if all_ok { "PASS" } else { "FAIL" },
        "total": recs.len(),
        "passed": pass,
        "failed": fail,
        "items": recs.iter().map(|r| json!({
            "id": r.id,
            "name": r.name,
            "status": match r.status { Status::Pass => "PASS", Status::Fail => "FAIL", Status::Skip => "SKIP" },
            "detail": r.detail,
        })).collect::<Vec<_>>(),
    });
    let out = base.join("t0-result.json");
    if let Ok(s) = serde_json::to_string_pretty(&json) {
        let _ = std::fs::write(&out, s);
        println!("结果文件：{}", out.display());
    }
    all_ok
}
