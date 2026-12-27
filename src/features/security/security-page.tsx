import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  Activity,
  ArchiveRestore,
  DatabaseZap,
  HardDriveDownload,
  LoaderCircle,
  ScrollText,
  ShieldCheck,
  TriangleAlert,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { core, CoreCommandError } from "@/lib/commands";
import type {
  AuditEntry,
  BackupHealth,
  BackupRecord,
  IntegrityReport,
  RestorePlan,
} from "@/types/contracts";

const KIND_LABEL: Record<BackupRecord["kind"], string> = {
  auto: "本机自动",
  manual: "手动",
  external: "外部迁移",
  pre_restore: "恢复前快照",
};

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

export function SecurityPage() {
  const [backups, setBackups] = useState<BackupRecord[]>([]);
  const [health, setHealth] = useState<BackupHealth | null>(null);
  const [integrity, setIntegrity] = useState<IntegrityReport | null>(null);
  const [audit, setAudit] = useState<AuditEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const [message, setMessage] = useState("");

  const [manualPassword, setManualPassword] = useState("");
  const [externalDir, setExternalDir] = useState("");
  const [externalPassword, setExternalPassword] = useState("");
  const [restorePath, setRestorePath] = useState("");
  const [restorePassword, setRestorePassword] = useState("");
  const [plan, setPlan] = useState<RestorePlan | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [backupList, healthData, integrityData, auditData] = await Promise.all([
        core.backupList(),
        core.backupHealth(),
        core.integrityCheck(),
        core.auditList(50),
      ]);
      setBackups(backupList);
      setHealth(healthData);
      setIntegrity(integrityData);
      setAudit(auditData);
    } catch (cause) {
      setError(asError(cause, "数据安全状态读取失败"));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  async function createLocalBackup(event: FormEvent) {
    event.preventDefault();
    setBusy("local");
    setError(null);
    setMessage("");
    try {
      const created = await core.backupCreate("manual", undefined, manualPassword || undefined);
      setMessage(`本机备份完成：${created.path}`);
      setManualPassword("");
      await refresh();
    } catch (cause) {
      setError(asError(cause, "本机备份失败"));
    } finally {
      setBusy(null);
    }
  }

  async function createExternalBackup(event: FormEvent) {
    event.preventDefault();
    setBusy("external");
    setError(null);
    setMessage("");
    try {
      const created = await core.backupCreate("external", externalDir, externalPassword);
      setMessage(
        `外部迁移备份完成：${created.path}。口令无法找回，请务必另行记录。`,
      );
      setExternalPassword("");
      await refresh();
    } catch (cause) {
      setError(asError(cause, "外部备份失败"));
    } finally {
      setBusy(null);
    }
  }

  async function makeRestorePlan(event: FormEvent) {
    event.preventDefault();
    setBusy("plan");
    setError(null);
    setMessage("");
    setPlan(null);
    try {
      const made = await core.backupRestorePlan(restorePath.trim());
      setPlan(made);
      setMessage("恢复计划已生成，请核对后点击执行恢复");
    } catch (cause) {
      setError(asError(cause, "恢复计划失败"));
    } finally {
      setBusy(null);
    }
  }

  async function runRestore() {
    if (!plan) return;
    setBusy("restore");
    setError(null);
    try {
      const result = await core.backupRestoreRun(
        restorePath.trim(),
        plan.planToken,
        restorePassword || undefined,
      );
      setMessage(
        result.restored
          ? `恢复完成。恢复前自动快照：${result.preRestoreBackup ?? "无"}`
          : "恢复未执行",
      );
      setPlan(null);
      await refresh();
    } catch (cause) {
      setError(asError(cause, "恢复执行失败，原库未被破坏"));
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="animate-enter mx-auto max-w-[1240px] px-7 py-8">
      <section className="flex items-end justify-between gap-6">
        <div>
          <Badge variant="secondary" className="mb-3">MVP 0.1 · T10</Badge>
          <h1 className="text-[28px] font-semibold tracking-tight">数据安全</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            本机自动备份绑定设备密钥不能换机；跨设备必须走外部迁移备份（独立口令）。
          </p>
        </div>
        <Button variant="outline" onClick={() => void refresh()} disabled={loading}>
          <Activity className={loading ? "h-4 w-4 animate-spin" : "h-4 w-4"} />
          刷新状态
        </Button>
      </section>

      {error ? (
        <div className="mt-5 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive">
          [{error.code}] {error.message}
        </div>
      ) : null}
      {message ? (
        <div className="mt-5 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-700">
          {message}
        </div>
      ) : null}

      {health ? (
        <section className="mt-6 grid grid-cols-4 gap-4">
          <StatCard
            icon={ShieldCheck}
            label="最近本机备份"
            value={health.lastLocalAt?.slice(0, 10) || "从未"}
            detail={health.staleDays !== null && health.staleDays > 7 ? `已 ${health.staleDays} 天未备份` : "7 天内有备份"}
            warn={health.staleDays !== null && health.staleDays > 7}
          />
          <StatCard
            icon={HardDriveDownload}
            label="最近外部备份"
            value={health.lastExternalAt?.slice(0, 10) || "从未"}
            detail="跨设备恢复只认这一条通道"
            warn={health.lastExternalAt === null}
          />
          <StatCard
            icon={TriangleAlert}
            label="同盘警告"
            value={health.sameDiskWarning ? "备份与数据库同盘" : "通过"}
            detail={health.sameDiskWarning ? "建议把外部备份放到另一块物理盘" : "外部备份不在系统盘"}
            warn={health.sameDiskWarning}
          />
          <StatCard
            icon={DatabaseZap}
            label="备份总数"
            value={String(health.totalBackups)}
            detail="自动轮转在本机备份目录"
            warn={false}
          />
        </section>
      ) : null}

      <section className="mt-6 grid grid-cols-[minmax(320px,1fr)_minmax(420px,1.4fr)] gap-5">
        <div className="space-y-5">
          <Card>
            <CardHeader>
              <CardTitle>创建本机备份</CardTitle>
              <CardDescription>设备密钥加密；填口令则改为口令加密</CardDescription>
            </CardHeader>
            <CardContent>
              <form onSubmit={createLocalBackup} className="space-y-3">
                <div className="space-y-1">
                  <Label htmlFor="local-pass">口令（可空 = 设备密钥）</Label>
                  <Input
                    id="local-pass"
                    type="password"
                    value={manualPassword}
                    onChange={(event) => setManualPassword(event.target.value)}
                    placeholder="至少 10 字符或 6 个单词"
                  />
                </div>
                <Button type="submit" disabled={busy !== null}>
                  {busy === "local" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                  立即备份
                </Button>
              </form>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>外部迁移备份（跨设备）</CardTitle>
              <CardDescription>Argon2id + 独立口令；这是唯一能换机的备份</CardDescription>
            </CardHeader>
            <CardContent>
              <form onSubmit={createExternalBackup} className="space-y-3">
                <div className="space-y-1">
                  <Label htmlFor="ext-dir">目标目录（U 盘 / 另一块盘）</Label>
                  <Input
                    id="ext-dir"
                    value={externalDir}
                    onChange={(event) => setExternalDir(event.target.value)}
                    placeholder="例：E:\ZHISHI-备份"
                    required
                  />
                </div>
                <div className="space-y-1">
                  <Label htmlFor="ext-pass">恢复口令（无法找回）</Label>
                  <Input
                    id="ext-pass"
                    type="password"
                    value={externalPassword}
                    onChange={(event) => setExternalPassword(event.target.value)}
                    required
                  />
                </div>
                <Button type="submit" disabled={busy !== null}>
                  {busy === "external" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                  导出迁移包
                </Button>
              </form>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>恢复演练 / 恢复</CardTitle>
              <CardDescription>
                先生成计划核对，再执行；执行前自动做恢复前快照
              </CardDescription>
            </CardHeader>
            <CardContent className="space-y-3">
              <form onSubmit={makeRestorePlan} className="space-y-3">
                <div className="space-y-1">
                  <Label htmlFor="restore-path">备份包路径</Label>
                  <Input
                    id="restore-path"
                    value={restorePath}
                    onChange={(event) => setRestorePath(event.target.value)}
                    placeholder="例：E:\ZHISHI-备份\zhishi-external-….zsbak"
                    required
                  />
                </div>
                <div className="space-y-1">
                  <Label htmlFor="restore-pass">口令（外部备份必填）</Label>
                  <Input
                    id="restore-pass"
                    type="password"
                    value={restorePassword}
                    onChange={(event) => setRestorePassword(event.target.value)}
                  />
                </div>
                <Button type="submit" variant="outline" disabled={busy !== null}>
                  {busy === "plan" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                  生成恢复计划
                </Button>
              </form>

              {plan ? (
                <div className="rounded-lg border border-border bg-muted/40 px-3 py-2 text-sm">
                  <div className="flex items-center justify-between">
                    <span className="font-medium">恢复计划</span>
                    <Badge variant={plan.compatible ? "secondary" : "destructive"}>
                      {plan.compatible ? "版本兼容" : "不兼容"}
                    </Badge>
                  </div>
                  <ul className="mt-2 space-y-1 text-xs text-muted-foreground">
                    <li>备份 schema：v{plan.backupSchemaVersion} / 当前：v{plan.currentSchemaVersion}</li>
                    <li>附件 {plan.attachmentCount} 个；恢复前自动快照：{plan.needPreBackup ? "会执行" : "空库不需要"}</li>
                    <li>计划 10 分钟内有效（{plan.expiresAt.slice(11, 19)}UTC 前）</li>
                    {plan.warnings.length > 0 ? (
                      <li className="text-amber-600">警告：{plan.warnings.join("；")}</li>
                    ) : null}
                  </ul>
                  <Button
                    className="mt-3"
                    variant="destructive"
                    onClick={() => void runRestore()}
                    disabled={busy !== null || !plan.compatible}
                  >
                    {busy === "restore" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <ArchiveRestore className="h-4 w-4" />}
                    执行恢复
                  </Button>
                </div>
              ) : null}
            </CardContent>
          </Card>
        </div>

        <div className="space-y-5">
          <Card>
            <CardHeader>
              <CardTitle>完整性巡检</CardTitle>
              <CardDescription>integrity_check + 外键检查 + 孤儿记录视图</CardDescription>
            </CardHeader>
            <CardContent>
              {integrity ? (
                <div className="grid grid-cols-2 gap-2 text-sm">
                  <div>integrity_check：<Badge variant={integrity.integrity === "ok" ? "secondary" : "destructive"}>{integrity.integrity}</Badge></div>
                  <div>外键违例：{integrity.foreignKeyViolations}</div>
                  <div>空间孤儿：{integrity.scopeOrphans}</div>
                  <div>schema：v{integrity.schemaVersion}</div>
                  <div className="col-span-2 text-xs text-muted-foreground">
                    教师 {integrity.counts.teachers} · 班级 {integrity.counts.classes} · 学生 {integrity.counts.students} · 教案 {integrity.counts.lessons} · 附件 {integrity.counts.attachments}
                  </div>
                </div>
              ) : (
                <p className="text-sm text-muted-foreground">尚未巡检。</p>
              )}
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>备份历史</CardTitle>
              <CardDescription>最近备份排在最前；外部备份带口令标记</CardDescription>
            </CardHeader>
            <CardContent className="max-h-72 space-y-2 overflow-y-auto">
              {backups.length === 0 ? (
                <p className="text-sm text-muted-foreground">还没有备份记录。</p>
              ) : (
                backups.map((backup) => (
                  <div key={backup.backupId} className="rounded-lg border border-border px-3 py-2">
                    <div className="flex items-center justify-between gap-2">
                      <Badge variant={backup.kind === "external" ? "default" : "secondary"}>
                        {KIND_LABEL[backup.kind]}
                      </Badge>
                      <span className="text-xs text-muted-foreground">{backup.createdAt.replace("T", " ").slice(0, 19)}</span>
                    </div>
                    <div className="mt-1 truncate text-xs text-muted-foreground" title={backup.path}>
                      {backup.path}
                    </div>
                    <div className="mt-1 text-xs text-muted-foreground">
                      {formatBytes(backup.sizeBytes)} · {backup.encryption === "passphrase" ? "口令加密" : "设备密钥"}
                      {backup.verified ? " · 已校验" : " · 未校验"}
                    </div>
                  </div>
                ))
              )}
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <ScrollText className="h-4 w-4" /> 审计留痕（最近 50 条）
              </CardTitle>
              <CardDescription>对象只存引用哈希，不落明文</CardDescription>
            </CardHeader>
            <CardContent className="max-h-72 space-y-1 overflow-y-auto">
              {audit.length === 0 ? (
                <p className="text-sm text-muted-foreground">暂无审计记录。</p>
              ) : (
                audit.map((entry) => (
                  <div key={entry.id} className="flex items-center justify-between rounded border border-border/60 px-2 py-1 text-xs">
                    <span className="font-mono">{entry.action}</span>
                    <span className="text-muted-foreground">{entry.at.replace("T", " ").slice(0, 19)}</span>
                    <Badge variant={entry.result === "ok" ? "secondary" : "destructive"}>{entry.result}</Badge>
                  </div>
                ))
              )}
            </CardContent>
          </Card>
        </div>
      </section>
    </div>
  );
}

function StatCard({
  icon: Icon,
  label,
  value,
  detail,
  warn,
}: {
  icon: typeof ShieldCheck;
  label: string;
  value: string;
  detail: string;
  warn: boolean;
}) {
  return (
    <div className={`rounded-xl border px-4 py-3 ${warn ? "border-amber-500/50 bg-amber-500/10" : "border-border bg-card"}`}>
      <div className="flex items-center gap-2 text-xs font-medium text-muted-foreground">
        <Icon className={`h-4 w-4 ${warn ? "text-amber-600" : "text-primary"}`} />
        {label}
      </div>
      <div className="mt-1 text-lg font-semibold">{value}</div>
      <div className="mt-0.5 text-xs text-muted-foreground">{detail}</div>
    </div>
  );
}

function asError(cause: unknown, fallback: string): CoreCommandError {
  return cause instanceof CoreCommandError
    ? cause
    : new CoreCommandError("E_INTERNAL", fallback);
}
