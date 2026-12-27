import { useCallback, useEffect, useState, type FormEvent } from "react";
import { KeyRound, LoaderCircle, PlugZap, Plus, ShieldCheck, Trash2 } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { ConfirmDialog, Modal, Notice, asErrorText } from "@/components/ui/modal";
import { core } from "@/lib/commands";
import { formatTime } from "@/lib/dates";
import type { AiProvider, AiProviderUpsertInput, AiTestResult } from "@/types/contracts";

const KIND_LABEL: Record<string, string> = {
  deepseek: "DeepSeek（官方接口）",
  openai_compatible: "OpenAI 兼容接口（可填中转或其他厂商）",
  ollama: "Ollama（本机模型，不需要密钥）",
};

type ProviderDraft = {
  id: string | null;
  name: string;
  kind: AiProviderUpsertInput["kind"];
  baseUrl: string;
  defaultModel: string;
  isDefault: boolean;
};

const EMPTY_DRAFT: ProviderDraft = { id: null, name: "", kind: "deepseek", baseUrl: "", defaultModel: "", isDefault: false };

export function AiSettingsPage() {
  const [providers, setProviders] = useState<AiProvider[]>([]);
  const [draft, setDraft] = useState<ProviderDraft | null>(null);
  const [keyDraft, setKeyDraft] = useState<Record<string, string>>({});
  const [tests, setTests] = useState<Record<string, AiTestResult>>({});
  const [deleting, setDeleting] = useState<AiProvider | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const load = useCallback(async () => {
    setProviders(await core.aiProviderList());
  }, []);

  useEffect(() => {
    void load().catch((cause) => setError(asErrorText(cause, "AI 设置读取失败")));
  }, [load]);

  async function run(key: string, action: () => Promise<void>, done?: string) {
    setBusy(key);
    setError(null);
    setMessage(null);
    try {
      await action();
      if (done) setMessage(done);
      await load();
    } catch (cause) {
      setError(asErrorText(cause, "操作失败"));
    } finally {
      setBusy(null);
    }
  }

  function saveProvider(event: FormEvent) {
    event.preventDefault();
    if (!draft) return;
    const name = draft.name.trim();
    if (!name) { setError("请给这个服务商起个名字"); return; }
    if (!draft.defaultModel.trim()) { setError("请填写模型名"); return; }
    const typedKey = keyDraft[draft.id ?? ""]?.trim();
    void run("save", async () => {
      const saved = await core.aiProviderUpsert({
        id: draft.id ?? undefined,
        name,
        kind: draft.kind,
        baseUrl: draft.baseUrl.trim() || undefined,
        defaultModel: draft.defaultModel.trim(),
        isDefault: draft.isDefault,
      });
      if (typedKey) await core.aiKeySet(saved.id, typedKey);
      setDraft(null);
      setKeyDraft({});
    }, typedKey ? "服务商配置已保存，密钥已加密存入本机" : "服务商配置已保存");
  }

  function saveKey(provider: AiProvider) {
    const key = keyDraft[provider.id]?.trim();
    if (!key) { setError("请先输入密钥"); return; }
    void run(`key-${provider.id}`, async () => {
      await core.aiKeySet(provider.id, key);
      setKeyDraft((current) => ({ ...current, [provider.id]: "" }));
    }, "密钥已更新（加密保存在本机，不会显示明文）");
  }

  function testProvider(provider: AiProvider) {
    void run(`test-${provider.id}`, async () => {
      const result = await core.aiProviderTest(provider.id);
      setTests((current) => ({ ...current, [provider.id]: result }));
    });
  }

  const ready = providers.filter((item) => item.hasKey || item.kind === "ollama").length;

  return (
    <div className="animate-enter mx-auto max-w-[1240px] px-7 py-8">
      <section className="flex flex-wrap items-end justify-between gap-6">
        <div>
          <h1 className="text-[28px] font-semibold tracking-tight">AI 设置</h1>
          <p className="mt-2 max-w-[720px] text-sm leading-6 text-muted-foreground">
            AI 是可选的增强：不配置，备课、排课、记录全部照常可用。密钥用系统加密保存，只显示"是否已配置"，不会显示明文，也不随备份导出明文。
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Badge variant={ready ? "default" : "outline"}>{ready ? `${ready} 个可用` : "尚未配置"}</Badge>
          <Button type="button" onClick={() => setDraft(EMPTY_DRAFT)}><Plus className="h-4 w-4" /> 添加服务商</Button>
        </div>
      </section>

      <Notice error={error} message={message} />

      <div className="mt-6 grid grid-cols-1 gap-5 lg:grid-cols-[minmax(0,1.5fr)_minmax(0,1fr)]">
        <div className="space-y-4">
          {providers.length === 0 ? (
            <Card>
              <CardContent className="py-8 text-center text-sm text-muted-foreground">还没有配置任何 AI 服务商。</CardContent>
            </Card>
          ) : null}
          {providers.map((provider) => {
            const result = tests[provider.id];
            return (
              <Card key={provider.id}>
                <CardHeader className="pb-3">
                  <CardTitle className="flex flex-wrap items-center gap-2 text-base">
                    {provider.name}
                    {provider.isDefault ? <Badge>默认</Badge> : null}
                    <Badge variant={provider.hasKey ? "secondary" : "outline"}>{provider.kind === "ollama" ? "本机模型" : provider.hasKey ? "密钥已配置" : "缺密钥"}</Badge>
                    <span className="ml-auto text-xs font-normal text-muted-foreground">{KIND_LABEL[provider.kind] ?? provider.kind}</span>
                  </CardTitle>
                </CardHeader>
                <CardContent className="space-y-3 text-sm">
                  <div className="grid grid-cols-2 gap-x-6 gap-y-1 text-xs text-muted-foreground">
                    <span>模型：{provider.defaultModel}</span>
                    <span>接口地址：{provider.baseUrl}</span>
                    <span>上次测试：{provider.lastTestedAt ? formatTime(provider.lastTestedAt) : "未测试"}</span>
                    <span>更新时间：{formatTime(provider.updatedAt)}</span>
                  </div>
                  {provider.kind !== "ollama" ? (
                    <div className="flex flex-wrap gap-2">
                      <Input
                        type="password"
                        value={keyDraft[provider.id] ?? ""}
                        onChange={(event) => setKeyDraft((current) => ({ ...current, [provider.id]: event.target.value }))}
                        placeholder={provider.hasKey ? "输入新密钥可替换" : "粘贴 API 密钥"}
                        className="min-w-[260px] flex-1"
                        autoComplete="off"
                      />
                      <Button type="button" variant="outline" onClick={() => saveKey(provider)} disabled={busy !== null || !keyDraft[provider.id]?.trim()}>
                        {busy === `key-${provider.id}` ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <KeyRound className="h-4 w-4" />}
                        保存密钥
                      </Button>
                      {provider.hasKey ? (
                        <Button type="button" variant="ghost" onClick={() => void run(`rmkey-${provider.id}`, async () => { await core.aiKeyRemove(provider.id); }, "密钥已移除")} disabled={busy !== null}>移除密钥</Button>
                      ) : null}
                    </div>
                  ) : null}
                  <div className="flex flex-wrap items-center gap-2">
                    <Button type="button" variant="outline" onClick={() => testProvider(provider)} disabled={busy !== null || (!provider.hasKey && provider.kind !== "ollama")}>
                      {busy === `test-${provider.id}` ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <PlugZap className="h-4 w-4" />}
                      测试连接
                    </Button>
                    {!provider.isDefault ? (
                      <Button type="button" variant="ghost" onClick={() => void run(`default-${provider.id}`, async () => {
                        await core.aiProviderUpsert({ id: provider.id, name: provider.name, kind: provider.kind as AiProviderUpsertInput["kind"], baseUrl: provider.baseUrl, defaultModel: provider.defaultModel, isDefault: true });
                      }, "已设为默认")} disabled={busy !== null}>设为默认</Button>
                    ) : null}
                    <Button type="button" variant="ghost" onClick={() => { setDraft({ id: provider.id, name: provider.name, kind: provider.kind as ProviderDraft["kind"], baseUrl: provider.baseUrl, defaultModel: provider.defaultModel, isDefault: provider.isDefault }); }} disabled={busy !== null}>编辑</Button>
                    <Button type="button" variant="ghost" onClick={() => setDeleting(provider)} disabled={busy !== null}><Trash2 className="h-4 w-4" /> 删除</Button>
                  </div>
                  {result ? (
                    <div className={`rounded-md border px-3 py-2 text-xs leading-5 ${result.ok ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-700" : "border-destructive/40 bg-destructive/10 text-destructive"}`}>
                      {result.ok ? `连接成功，耗时 ${result.latencyMs} 毫秒。` : `连接失败（${result.errorCode || "未知错误"}）：${result.message}`}
                      <span className="ml-2 opacity-75">{formatTime(result.testedAt)}</span>
                    </div>
                  ) : null}
                </CardContent>
              </Card>
            );
          })}
        </div>

        <Card className="self-start">
          <CardHeader>
            <CardTitle className="flex items-center gap-2 text-base"><ShieldCheck className="h-4 w-4" /> 学生数据与授权</CardTitle>
          </CardHeader>
          <CardContent className="space-y-3 text-sm leading-6 text-muted-foreground">
            <p><b className="text-foreground">只在你点击时才调用。</b>软件不会在后台自动把备课、记录发到任何服务器。</p>
            <p><b className="text-foreground">发送前先看一遍。</b>每一次 AI 调用都会弹出完整的待发送内容；如果内容可能带学生姓名或表现，还要额外勾选确认才会发出。</p>
            <p><b className="text-foreground">默认不发学生信息。</b>教案辅助只发送教学安排；课堂记录整理和课后反思由你自己决定是否带上原始记录。</p>
            <p><b className="text-foreground">本机留痕。</b>每次调用会记录用途、模型和耗时，不保存发出去的原文；数据库里也不保存 AI 回复，回复只显示在当前页面。</p>
            <p><b className="text-foreground">Ollama</b> 可以在本机运行模型，内容不出电脑，适合不想用外部接口的情况。</p>
          </CardContent>
        </Card>
      </div>

      {draft ? (
        <Modal
          title={draft.id ? "编辑 AI 服务商" : "添加 AI 服务商"}
          description="保存后回到列表填密钥并测试连接。"
          onClose={() => setDraft(null)}
          footer={
            <>
              <Button type="button" variant="outline" onClick={() => setDraft(null)}>取消</Button>
              <Button type="button" onClick={saveProvider} disabled={busy !== null}>{busy === "save" ? "保存中…" : "保存"}</Button>
            </>
          }
        >
          <form onSubmit={saveProvider} className="grid grid-cols-2 gap-3">
            <label className="space-y-1 text-sm">
              <span className="text-xs text-muted-foreground">名称</span>
              <Input value={draft.name} onChange={(event) => setDraft({ ...draft, name: event.target.value })} placeholder="例：我的 DeepSeek" />
            </label>
            <label className="space-y-1 text-sm">
              <span className="text-xs text-muted-foreground">接口类型</span>
              <select value={draft.kind} onChange={(event) => setDraft({ ...draft, kind: event.target.value as ProviderDraft["kind"] })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
                <option value="deepseek">DeepSeek（官方接口）</option>
                <option value="openai_compatible">OpenAI 兼容接口</option>
                <option value="ollama">Ollama（本机）</option>
              </select>
            </label>
            <label className="col-span-2 space-y-1 text-sm">
              <span className="text-xs text-muted-foreground">模型名</span>
              <Input value={draft.defaultModel} onChange={(event) => setDraft({ ...draft, defaultModel: event.target.value })} placeholder={draft.kind === "deepseek" ? "例：deepseek-chat" : draft.kind === "ollama" ? "例：qwen2.5:7b" : "例：gpt-4o-mini"} />
            </label>
            <label className="col-span-2 space-y-1 text-sm">
              <span className="text-xs text-muted-foreground">接口地址（{draft.kind === "openai_compatible" ? "必填" : "留空用默认"}）</span>
              <Input value={draft.baseUrl} onChange={(event) => setDraft({ ...draft, baseUrl: event.target.value })} placeholder={draft.kind === "ollama" ? "http://127.0.0.1:11434" : "https://…/v1"} />
            </label>
            {draft.kind !== "ollama" ? (
              <label className="col-span-2 space-y-1 text-sm">
                <span className="text-xs text-muted-foreground">API 密钥（也可保存后再填）</span>
                <Input type="password" value={keyDraft[draft.id ?? ""] ?? ""} onChange={(event) => setKeyDraft((current) => ({ ...current, [draft.id ?? ""]: event.target.value }))} autoComplete="off" />
              </label>
            ) : null}
            <label className="col-span-2 flex items-center gap-2 text-sm">
              <input type="checkbox" checked={draft.isDefault} onChange={(event) => setDraft({ ...draft, isDefault: event.target.checked })} />
              设为默认服务商
            </label>
          </form>
        </Modal>
      ) : null}

      <ConfirmDialog
        open={deleting !== null}
        title="删除这个 AI 服务商？"
        message={deleting ? <>删除「{deleting.name}」会同时清掉保存在本机的密钥。之前的调用留痕记录保留。</> : null}
        confirmLabel="删除" destructive busy={busy === "delete"}
        onConfirm={() => { const target = deleting; if (!target) return; void run("delete", async () => { await core.aiProviderDelete(target.id); setDeleting(null); }, "已删除"); }}
        onCancel={() => setDeleting(null)}
      />
    </div>
  );
}
