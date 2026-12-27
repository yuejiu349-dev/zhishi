import { useCallback, useEffect, useState } from "react";
import { Bot, LoaderCircle, Send, ShieldCheck, X } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { core, CoreCommandError } from "@/lib/commands";
import type { AiChatMessage, AiChatPreview, AiProvider } from "@/types/contracts";

export type AiPreset = {
  id: string;
  label: string;
  purpose: string;
  buildMessages: () => AiChatMessage[];
  involvesStudents: boolean;
};

type AiAssistantProps = {
  presets: AiPreset[];
  onOpenSettings?: () => void;
};

/// AI 助手入口：未配置服务商时给出明确指引（其余功能不受影响）；
/// 发送前必须先预览并确认将要发出的确切内容；涉及学生数据时自动走一次性数据授权。
export function AiAssistant({ presets, onOpenSettings }: AiAssistantProps) {
  const [providers, setProviders] = useState<AiProvider[] | null>(null);
  const [activePreset, setActivePreset] = useState<AiPreset | null>(null);
  const [containsStudentData, setContainsStudentData] = useState(false);
  const [preview, setPreview] = useState<AiChatPreview | null>(null);
  const [result, setResult] = useState<string>("");
  const [busy, setBusy] = useState<"preview" | "send" | null>(null);
  const [error, setError] = useState<string>("");

  const loadProviders = useCallback(async () => {
    try {
      setProviders(await core.aiProviderList());
    } catch {
      setProviders([]);
    }
  }, []);

  useEffect(() => {
    void loadProviders();
  }, [loadProviders]);

  const configured = (providers ?? []).some((item) => item.hasKey);

  async function openPreview(preset: AiPreset, studentData: boolean) {
    setActivePreset(preset);
    setContainsStudentData(studentData);
    setPreview(null);
    setResult("");
    setError("");
    setBusy("preview");
    try {
      const data = await core.aiChatPreview({
        messages: preset.buildMessages(),
        containsStudentData: studentData,
        purpose: preset.purpose,
      });
      setPreview(data);
    } catch (cause) {
      setError(errorText(cause, "生成发送预览失败"));
    } finally {
      setBusy(null);
    }
  }

  async function toggleStudentData(checked: boolean) {
    if (!activePreset) return;
    setContainsStudentData(checked);
    setBusy("preview");
    setError("");
    try {
      const data = await core.aiChatPreview({
        messages: activePreset.buildMessages(),
        containsStudentData: checked,
        purpose: activePreset.purpose,
      });
      setPreview(data);
    } catch (cause) {
      setError(errorText(cause, "生成发送预览失败"));
    } finally {
      setBusy(null);
    }
  }

  async function confirmSend() {
    if (!activePreset || !preview) return;
    setBusy("send");
    setError("");
    try {
      let grantId: string | undefined;
      if (containsStudentData) {
        const grant = await core.aiGrantCreate({
          purpose: activePreset.purpose,
          level: "L1",
          payloadHash: preview.payloadHash,
          includeNames: false,
        });
        grantId = grant.id;
      }
      const reply = await core.aiChatSend({
        messages: activePreset.buildMessages(),
        containsStudentData,
        grantId,
        purpose: activePreset.purpose,
      });
      setResult(reply.content || "（AI 未返回内容）");
      setPreview(null);
      setActivePreset(null);
    } catch (cause) {
      setError(errorText(cause, "AI 调用失败"));
    } finally {
      setBusy(null);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Bot className="h-4 w-4" /> AI 助手
        </CardTitle>
        <CardDescription>
          {providers === null
            ? "正在读取 AI 配置…"
            : configured
              ? "发送前会先展示将要发出的确切内容，确认后才调用；涉及学生数据需一次性授权"
              : "尚未配置 AI 服务：请先到「系统状态」页保存服务商与密钥；本页其余功能不受影响"}
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        <div className="flex flex-wrap gap-2">
          {presets.map((preset) => (
            <Button
              key={preset.id}
              variant="outline"
              size="sm"
              disabled={!configured || busy !== null}
              onClick={() => void openPreview(preset, preset.involvesStudents)}
            >
              {busy === "preview" && activePreset?.id === preset.id ? (
                <LoaderCircle className="h-4 w-4 animate-spin" />
              ) : null}
              {preset.label}
            </Button>
          ))}
          {!configured && onOpenSettings ? (
            <Button size="sm" onClick={onOpenSettings}>
              去配置 AI 服务
            </Button>
          ) : null}
        </div>
        {error ? (
          <div className="rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2 text-sm text-destructive">
            {error}
          </div>
        ) : null}
        {result ? (
          <div className="whitespace-pre-wrap rounded-lg border border-border bg-secondary/40 px-4 py-3 text-sm leading-6">
            {result}
          </div>
        ) : null}
      </CardContent>

      {activePreset && preview ? (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-6">
          <div className="max-h-[86vh] w-full max-w-[720px] overflow-y-auto rounded-xl border bg-card shadow-xl">
            <div className="flex items-center justify-between border-b px-5 py-4">
              <div className="flex items-center gap-2">
                <ShieldCheck className="h-4 w-4 text-primary" />
                <span className="font-medium">发送前确认：将要发出的确切内容</span>
              </div>
              <Button
                size="icon"
                variant="ghost"
                onClick={() => {
                  setActivePreset(null);
                  setPreview(null);
                }}
                aria-label="关闭确认框"
              >
                <X className="h-4 w-4" />
              </Button>
            </div>
            <div className="space-y-3 px-5 py-4">
              <div className="flex flex-wrap items-center gap-2 text-sm">
                <Badge variant="secondary">{preview.providerName}</Badge>
                <Badge variant="outline">{preview.model}</Badge>
                <span className="font-mono text-xs text-muted-foreground">
                  SHA-256 {preview.payloadHash.slice(0, 16)}…
                </span>
              </div>
              <pre className="max-h-[320px] overflow-auto whitespace-pre-wrap rounded-lg bg-secondary/50 p-3 font-mono text-xs leading-5">
                {preview.payloadJson}
              </pre>
              <label className="flex items-start gap-2 text-sm">
                <input
                  type="checkbox"
                  className="mt-1"
                  checked={containsStudentData}
                  onChange={(event) => void toggleStudentData(event.target.checked)}
                />
                <span>
                  本次内容涉及学生数据
                  <span className="block text-xs text-muted-foreground">
                    勾选后，确认发送时将先创建一次性数据授权（30 分钟内有效、仅限本次内容），再调用 AI。
                  </span>
                </span>
              </label>
              {error ? (
                <div className="rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2 text-sm text-destructive">
                  {error}
                </div>
              ) : null}
              <div className="flex justify-end gap-2 pt-1">
                <Button
                  variant="outline"
                  onClick={() => {
                    setActivePreset(null);
                    setPreview(null);
                  }}
                  disabled={busy !== null}
                >
                  取消
                </Button>
                <Button onClick={() => void confirmSend()} disabled={busy !== null}>
                  {busy === "send" ? (
                    <LoaderCircle className="h-4 w-4 animate-spin" />
                  ) : (
                    <Send className="h-4 w-4" />
                  )}
                  确认发送
                </Button>
              </div>
            </div>
          </div>
        </div>
      ) : null}
    </Card>
  );
}

function errorText(cause: unknown, fallback: string): string {
  return cause instanceof CoreCommandError ? `[${cause.code}] ${cause.message}` : fallback;
}
