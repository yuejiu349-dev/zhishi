import { useCallback, useEffect, useState } from "react";
import { Bot, DatabaseBackup, Plus, PlugZap, Trash2 } from "lucide-react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { core } from "@/lib/commands";
import type { AiProvider, AppInfo } from "@/types/contracts";
import { Badge, Button, Card, ErrorBar, Input, Label, OkBar, Select, errText } from "@/components/ui";

/** 设置：AI 服务商（密钥只写后端）+ 加密备份导出/恢复 */
export function SettingsPage({ appInfo, onRestored }: { appInfo: AppInfo | null; onRestored: (i: AppInfo) => void }) {
  const [providers, setProviders] = useState<AiProvider[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [ok, setOk] = useState<string | null>(null);
  const [name, setName] = useState("DeepSeek");
  const [baseUrl, setBaseUrl] = useState("https://api.deepseek.com");
  const [model, setModel] = useState("deepseek-chat");
  const [apiKey, setApiKey] = useState("");
  const [isDefault, setIsDefault] = useState(true);
  const [testing, setTesting] = useState<string | null>(null);

  const [backupPw, setBackupPw] = useState("");
  const [restorePw, setRestorePw] = useState("");
  const [restorePass, setRestorePass] = useState("");

  const load = useCallback(async () => {
    try { setProviders(await core.aiProviderList()); }
    catch (e) { setError(errText(e, "读取 AI 服务商失败")); }
  }, []);

  useEffect(() => { void load(); }, [load]);

  async function saveProvider() {
    if (!name.trim() || !baseUrl.trim() || !model.trim()) { setError("名称、API 地址、模型不能为空"); return; }
    try {
      await core.aiProviderSave(undefined, name.trim(), "openai_compatible", baseUrl.trim(), model.trim(), apiKey || undefined, isDefault);
      setApiKey("");
      setOk("服务商已保存（密钥只存放在后端，前端不保存、不回显）");
      await load();
    } catch (e) { setError(errText(e, "保存服务商失败")); }
  }

  async function testProvider(id: string) {
    setTesting(id);
    setError(null);
    try {
      await core.aiProviderTest(id);
      setOk("连通性测试通过");
    } catch (e) {
      setError(errText(e, "连通性测试失败"));
    } finally {
      setTesting(null);
      await load();
    }
  }

  async function exportBackup() {
    if (backupPw.length < 6) { setError("备份口令至少 6 位"); return; }
    try {
      const dest = await saveDialog({ defaultPath: "zhishi-backup.zip" });
      if (!dest) return;
      await core.backupExport(dest, backupPw);
      setBackupPw("");
      setOk(`备份包已导出到 ${dest}（口令加密，换机恢复时需要这个口令）`);
    } catch (e) { setError(errText(e, "导出备份失败")); }
  }

  async function restoreBackup() {
    try {
      const zip = await openDialog({ multiple: false, directory: false, filters: [{ name: "知师备份包", extensions: ["zip"] }] });
      if (typeof zip !== "string" || !zip) return;
      if (restorePw.length < 6) { setError("先填备份包口令"); return; }
      const info = await core.backupRestore(zip, restorePw, appInfo?.dataDir ?? "", restorePass || "zhishi-local");
      setOk("恢复完成，数据已切换到备份内容");
      onRestored(info);
    } catch (e) { setError(errText(e, "恢复失败（口令错误或备份包损坏时会出现）")); }
  }

  return (
    <div className="space-y-4">
      <ErrorBar message={error} />
      <OkBar message={ok} />
      <Card className="p-4">
        <div className="mb-1 flex items-center gap-2 font-semibold"><Bot className="h-4 w-4 text-pine" />AI 服务商（可选）</div>
        <p className="mb-3 text-sm text-muted">统一适配 OpenAI 兼容接口，默认 DeepSeek。没有配置或断网时，只有 AI 功能不可用，其他功能照常。API 密钥只交给 Rust 后端保管，不进前端、不进日志。</p>
        <div className="grid grid-cols-2 gap-3">
          <div><Label>名称</Label><Input value={name} onChange={(e) => setName(e.target.value)} /></div>
          <div><Label>模型</Label><Input value={model} onChange={(e) => setModel(e.target.value)} /></div>
          <div className="col-span-2"><Label>API 地址</Label><Input value={baseUrl} onChange={(e) => setBaseUrl(e.target.value)} /></div>
          <div className="col-span-2"><Label>API 密钥（只写不读，留空表示不修改）</Label><Input type="password" value={apiKey} onChange={(e) => setApiKey(e.target.value)} placeholder="sk-…" autoComplete="off" /></div>
          <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={isDefault} onChange={(e) => setIsDefault(e.target.checked)} />设为默认服务商</label>
          <div className="text-right"><Button onClick={saveProvider}><Plus className="h-4 w-4" />保存服务商</Button></div>
        </div>
        <div className="mt-3 space-y-2">
          {providers.map((p) => (
            <div key={p.id} className="flex items-center gap-3 rounded-lg border border-line bg-white px-3 py-2.5 text-sm">
              <div className="min-w-0 flex-1">
                <span className="font-medium">{p.name}</span>
                <span className="text-muted"> · {p.defaultModel} · {p.baseUrl}</span>
              </div>
              {p.isDefault && <Badge tone="green">默认</Badge>}
              <Badge tone={p.status === "ok" ? "green" : p.status === "failed" ? "warn" : "gray"}>{p.status === "ok" ? "连通正常" : p.status === "failed" ? "连通失败" : "未测试"}</Badge>
              <Badge tone={p.hasKey ? "green" : "warn"}>{p.hasKey ? "已配密钥" : "未配密钥"}</Badge>
              <Button variant="ghost" onClick={() => testProvider(p.id)} disabled={testing === p.id}><PlugZap className="h-4 w-4" />{testing === p.id ? "测试中…" : "测试连接"}</Button>
              <button className="text-warn hover:underline" onClick={async () => { await core.aiProviderDelete(p.id); await load(); }}><Trash2 className="h-4 w-4" /></button>
            </div>
          ))}
          {providers.length === 0 && <p className="text-sm text-muted">还没有服务商，填好上面的表单保存即可。</p>}
        </div>
      </Card>

      <Card className="p-4">
        <div className="mb-1 flex items-center gap-2 font-semibold"><DatabaseBackup className="h-4 w-4 text-pine" />备份与跨设备恢复</div>
        <p className="mb-3 text-sm text-muted">外部备份包用你的口令加密（Argon2id 派生密钥），可拷到 U 盘换机恢复；口令错误打不开。本机数据目录：{appInfo?.dataDir ?? "（未打开）"}</p>
        <div className="grid gap-3 md:grid-cols-2">
          <div className="rounded-lg border border-line p-3">
            <Label>导出备份包</Label>
            <div className="flex gap-2">
              <Input type="password" placeholder="设置备份口令（至少 6 位）" value={backupPw} onChange={(e) => setBackupPw(e.target.value)} />
              <Button onClick={exportBackup}>导出</Button>
            </div>
          </div>
          <div className="rounded-lg border border-line p-3">
            <Label>从备份包恢复（会替换当前数据，请谨慎）</Label>
            <div className="flex gap-2">
              <Input type="password" placeholder="备份包口令" value={restorePw} onChange={(e) => setRestorePw(e.target.value)} />
              <Input type="password" placeholder="恢复后本机口令（留空用默认）" value={restorePass} onChange={(e) => setRestorePass(e.target.value)} />
              <Button variant="ghost" onClick={restoreBackup}>选择备份包并恢复</Button>
            </div>
          </div>
        </div>
      </Card>

      <Card className="p-4">
        <div className="mb-1 font-semibold">关于</div>
        <p className="text-sm text-muted">知师 ZHISHI {appInfo?.version ?? ""} · 数据库结构版本 {appInfo?.schemaVersion ?? "-"} · 本地优先：无账号、无网络也可使用全部业务功能。</p>
        <Select className="hidden"><option>占位</option></Select>
      </Card>
    </div>
  );
}
