import { useCallback, useEffect, useState } from "react";
import { Bot, KeyRound, LoaderCircle, PlugZap, Save, Trash2 } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { core, CoreCommandError } from "@/lib/commands";
import type { AiProvider } from "@/types/contracts";

const EMPTY_FORM = {
  id: "",
  name: "",
  kind: "deepseek",
  baseUrl: "https://api.deepseek.com/v1",
  defaultModel: "deepseek-chat",
  apiKey: "",
  isDefault: true,
};

/// AI 服务设置：服务商与密钥只保存在本机（密钥经系统加密存储，不进数据库、不回前端）；
/// 未配置或不可用时，应用其余功能照常工作。
export function AiSettings() {
  const [providers, setProviders] = useState<AiProvider[]>([]);
  const [form, setForm] = useState(EMPTY_FORM);
  const [testResult, setTestResult] = useState<string>("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");

  const refresh = useCallback(async () => {
    setProviders(await core.aiProviderList());
  }, []);

  useEffect(() => {
    refresh().catch((cause) => setError(errorText(cause, "读取 AI 服务配置失败")));
  }, [refresh]);

  async function run(key: string, action: () => Promise<void>, fallback: string, okText?: string) {
    setBusy(key);
    setError("");
    setMessage("");
    try {
      await action();
      await refresh();
      if (okText) setMessage(okText);
    } catch (cause) {
      setError(errorText(cause, fallback));
    } finally {
      setBusy(null);
    }
  }

  return (
    <Card className="mt-6">
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          <Bot className="h-4 w-4" /> AI 服务（DeepSeek / OpenAI 兼容）
        </CardTitle>
        <CardDescription>
          密钥只保存在本机系统加密区，数据库只记引用、前端永不接触明文；AI 不可用时其余功能不受影响
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        {error ? (
          <div className="rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2 text-sm text-destructive">{error}</div>
        ) : null}
        {message ? (
          <div className="rounded-md border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-sm text-emerald-700">{message}</div>
        ) : null}

        <div className="space-y-2">
          {providers.length === 0 ? (
            <p className="text-sm text-muted-foreground">
              尚未配置任何 AI 服务。用下方表单添加 DeepSeek 或其他 OpenAI 兼容服务。
            </p>
          ) : (
            providers.map((provider) => (
              <div key={provider.id} className="flex items-center justify-between gap-3 rounded-lg border border-border px-3 py-2">
                <div className="min-w-0 text-sm">
                  <span className="font-medium">{provider.name}</span>
                  <span className="ml-2 text-muted-foreground">
                    {provider.kind === "deepseek" ? "DeepSeek" : "OpenAI 兼容"} · {provider.defaultModel}
                  </span>
                  <div className="mt-1 flex flex-wrap gap-1.5">
                    {provider.isDefault ? <Badge variant="secondary">默认</Badge> : null}
                    <Badge variant={provider.hasKey ? "secondary" : "destructive"}>
                      <KeyRound className="mr-1 h-3 w-3" />
                      {provider.hasKey ? "密钥已保存" : "未保存密钥"}
                    </Badge>
                    <Badge variant="outline">
                      {provider.status === "ok" ? "连接正常" : provider.status === "error" ? "连接异常" : "未测试"}
                    </Badge>
                    {provider.lastTestedAt ? (
                      <span className="text-xs text-muted-foreground">
                        上次测试 {provider.lastTestedAt.slice(0, 16).replace("T", " ")}
                      </span>
                    ) : null}
                  </div>
                  <div className="truncate font-mono text-xs text-muted-foreground">{provider.baseUrl}</div>
                </div>
                <div className="flex shrink-0 gap-1.5">
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={busy !== null}
                    onClick={() => void run(`test-${provider.id}`, async () => {
                      const result = await core.aiProviderTest(provider.id);
                      setTestResult(`${provider.name}：${result.message}${result.latencyMs != null ? `（${result.latencyMs} ms）` : ""}`);
                    }, "测试连接失败")}
                  >
                    {busy === `test-${provider.id}` ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <PlugZap className="h-4 w-4" />}
                    测试
                  </Button>
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={busy !== null}
                    onClick={() =>
                      setForm({
                        id: provider.id,
                        name: provider.name,
                        kind: provider.kind,
                        baseUrl: provider.baseUrl,
                        defaultModel: provider.defaultModel,
                        apiKey: "",
                        isDefault: provider.isDefault,
                      })
                    }
                  >
                    编辑
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={busy !== null}
                    onClick={() => void run(`del-${provider.id}`, async () => {
                      await core.aiProviderDelete(provider.id);
                      if (form.id === provider.id) setForm(EMPTY_FORM);
                    }, "删除服务商失败", "服务商已删除，本机密钥文件同步移除")}
                    aria-label="删除服务商"
                  >
                    <Trash2 className="h-4 w-4" />
                  </Button>
                </div>
              </div>
            ))
          )}
          {testResult ? <p className="text-sm text-muted-foreground">{testResult}</p> : null}
        </div>

        <div className="space-y-2 border-t pt-4">
          <div className="flex items-center justify-between">
            <Label>{form.id ? `编辑服务商：${form.name}` : "添加服务商"}</Label>
            <div className="flex gap-1.5">
              <Button
                size="sm"
                variant="outline"
                onClick={() =>
                  setForm({
                    ...EMPTY_FORM,
                    name: "DeepSeek",
                    kind: "deepseek",
                    baseUrl: "https://api.deepseek.com/v1",
                    defaultModel: "deepseek-chat",
                  })
                }
              >
                DeepSeek 预设
              </Button>
              {form.id ? (
                <Button size="sm" variant="ghost" onClick={() => setForm(EMPTY_FORM)}>
                  取消编辑
                </Button>
              ) : null}
            </div>
          </div>
          <div className="grid grid-cols-2 gap-2">
            <Input
              value={form.name}
              onChange={(event) => setForm((cur) => ({ ...cur, name: event.target.value }))}
              placeholder="服务商名称，如 DeepSeek"
              aria-label="服务商名称"
            />
            <select
              value={form.kind}
              onChange={(event) => setForm((cur) => ({ ...cur, kind: event.target.value }))}
              className="h-10 rounded-lg border border-input bg-background px-2 text-sm"
              aria-label="服务商类型"
            >
              <option value="deepseek">DeepSeek</option>
              <option value="openai_compatible">OpenAI 兼容</option>
            </select>
            <Input
              value={form.baseUrl}
              onChange={(event) => setForm((cur) => ({ ...cur, baseUrl: event.target.value }))}
              placeholder="服务地址，如 https://api.deepseek.com/v1"
              aria-label="服务地址"
            />
            <Input
              value={form.defaultModel}
              onChange={(event) => setForm((cur) => ({ ...cur, defaultModel: event.target.value }))}
              placeholder="默认模型，如 deepseek-chat"
              aria-label="默认模型"
            />
          </div>
          <div className="space-y-1">
            <Label htmlFor="ai-key">API 密钥（只写入本机加密区，保存后不再显示）</Label>
            <Input
              id="ai-key"
              type="password"
              autoComplete="off"
              value={form.apiKey}
              onChange={(event) => setForm((cur) => ({ ...cur, apiKey: event.target.value }))}
              placeholder={form.id ? "留空表示不修改已保存的密钥" : "sk-…"}
            />
          </div>
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={form.isDefault}
              onChange={(event) => setForm((cur) => ({ ...cur, isDefault: event.target.checked }))}
            />
            设为默认服务商
          </label>
          <Button
            disabled={busy !== null || !form.name.trim() || !form.baseUrl.trim() || !form.defaultModel.trim()}
            onClick={() => void run("save", async () => {
              await core.aiProviderSave({
                id: form.id || undefined,
                name: form.name.trim(),
                kind: form.kind,
                baseUrl: form.baseUrl.trim(),
                defaultModel: form.defaultModel.trim(),
                apiKey: form.apiKey.trim() || undefined,
                isDefault: form.isDefault,
              });
              setForm(EMPTY_FORM);
            }, "保存 AI 服务失败", "AI 服务已保存（密钥只存本机加密区）")}
          >
            {busy === "save" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Save className="h-4 w-4" />}
            保存服务商
          </Button>
        </div>
      </CardContent>
    </Card>
  );
}

function errorText(cause: unknown, fallback: string): string {
  return cause instanceof CoreCommandError ? `[${cause.code}] ${cause.message}` : fallback;
}
