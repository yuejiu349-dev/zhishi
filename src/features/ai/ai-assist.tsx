import { useCallback, useState, type ReactNode } from "react";
import { AlertTriangle, LoaderCircle, Send } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Modal } from "@/components/ui/modal";
import { core } from "@/lib/commands";
import type { AiChatMessage, AiProvider } from "@/types/contracts";

export type AiAssistRequest = {
  /** 留痕用，例：lesson_plan_assist / class_notes_tidy / reflection_assist。 */
  purpose: string;
  title: string;
  messages: AiChatMessage[];
  /** 内容可能带学生信息时置 true：确认框会要求额外勾选。 */
  involvesStudents: boolean;
  /** 给教师看的一句话说明这次为什么要发。 */
  why: string;
};

/**
 * 所有 AI 调用的唯一入口：先把将要发送的全部内容原样给教师看，确认后才发出。
 * 没有配置可用服务商时不发请求，只提示去设置。
 */
export function useAiAssist() {
  const [pending, setPending] = useState<AiAssistRequest | null>(null);
  const [provider, setProvider] = useState<AiProvider | null | undefined>(undefined);
  const [agreed, setAgreed] = useState(false);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [reply, setReply] = useState<string | null>(null);

  const ask = useCallback(async (request: AiAssistRequest): Promise<string | null> => {
    setError(null);
    setReply(null);
    setAgreed(false);
    const providers = await core.aiProviderList();
    const usable = providers.find((item) => item.isDefault && item.hasKey) ?? providers.find((item) => item.hasKey);
    setProvider(usable ?? null);
    setPending(request);
    return null;
  }, []);

  const confirm = useCallback(async () => {
    if (!pending || !provider) {
      setPending(null);
      return;
    }
    setRunning(true);
    setError(null);
    try {
      const result = await core.aiChat({
        providerId: provider.id,
        purpose: pending.purpose,
        messages: pending.messages,
        temperature: 0.4,
      });
      setReply(result.content);
      setPending(null);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "AI 调用失败");
    } finally {
      setRunning(false);
    }
  }, [pending, provider]);

  const close = useCallback(() => {
    if (running) return;
    setPending(null);
  }, [running]);

  const dialog: ReactNode = pending ? (
    <Modal
      title={pending.title}
      description={pending.why}
      size="lg"
      onClose={close}
      footer={
        !provider ? (
          <Button type="button" variant="outline" onClick={close}>知道了</Button>
        ) : (
          <>
            <Button type="button" variant="outline" onClick={close} disabled={running}>不发送</Button>
            <Button type="button" onClick={() => void confirm()} disabled={running || (pending.involvesStudents && !agreed)}>
              {running ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Send className="h-4 w-4" />}
              {running ? "等待 AI 回复…" : "确认发送"}
            </Button>
          </>
        )
      }
    >
      {!provider ? (
        <p className="text-sm leading-6 text-muted-foreground">
          还没有配置可用的 AI 服务商。请先到「AI 设置」添加服务商、填入密钥并测试连接，再回来使用 AI 辅助。你的内容没有被发送。
        </p>
      ) : (
        <>
          <p className="text-sm leading-6">
            将发送给 <b>{provider.name}</b>（模型 {provider.defaultModel}）。以下就是全部发送内容，服务器地址 {provider.baseUrl}。
          </p>
          {pending.involvesStudents ? (
            <div className="mt-3 flex items-start gap-2 rounded-md border border-amber-500/50 bg-amber-500/10 px-3 py-2 text-sm leading-6 text-amber-800">
              <AlertTriangle className="mt-1 h-4 w-4 shrink-0" />
              <label className="flex cursor-pointer items-start gap-2">
                <input type="checkbox" className="mt-1.5" checked={agreed} onChange={(event) => setAgreed(event.target.checked)} />
                <span>这些内容可能带有学生姓名或表现等个人信息。我已核对下方内容，同意把其中必要部分发送给该服务商。</span>
              </label>
            </div>
          ) : (
            <p className="mt-3 text-xs leading-5 text-muted-foreground">这次发送的是教案与教学安排，不含学生个人信息。</p>
          )}
          <div className="mt-3 max-h-[320px] space-y-2 overflow-y-auto rounded-lg border bg-secondary/30 p-3">
            {pending.messages.map((message, index) => (
              <div key={index}>
                <p className="text-[11px] font-medium uppercase tracking-wider text-muted-foreground">
                  {message.role === "system" ? "系统要求" : message.role === "user" ? "发送的内容" : "对话"}
                </p>
                <p className="whitespace-pre-wrap text-sm leading-6">{message.content}</p>
              </div>
            ))}
          </div>
          {error ? <p className="mt-3 text-sm text-destructive">{error}</p> : null}
        </>
      )}
    </Modal>
  ) : null;

  return { ask, dialog, reply, error, running, clearReply: () => setReply(null) };
}
