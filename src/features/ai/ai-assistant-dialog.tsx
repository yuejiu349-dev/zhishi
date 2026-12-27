import { useEffect, useMemo, useState } from "react";
import { core } from "@/lib/commands";
import type { AiProvider, ChatMessage, ChatPreview, Session, WorkTask } from "@/types/contracts";
import { Button, ErrorBar, Label, Modal, Textarea, errText } from "@/components/ui";

/**
 * AI 工作助手：组装上下文 → 预览确切发送内容 → 教师确认（涉学生数据需授权）→ 发送。
 * 生成内容只展示，不直接写入业务数据，由教师自行取用。
 */
export function AiAssistantDialog({ open, onClose, teacherId, preset, sessions, tasks }: {
  open: boolean;
  onClose: () => void;
  teacherId?: string;
  preset: { label: string; purpose: string };
  sessions: Session[];
  tasks: WorkTask[];
}) {
  const [providers, setProviders] = useState<AiProvider[]>([]);
  const [providerId, setProviderId] = useState<string>("");
  const [preview, setPreview] = useState<ChatPreview | null>(null);
  const [containsStudent, setContainsStudent] = useState(false);
  const [includeNames, setIncludeNames] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const messages: ChatMessage[] = useMemo(() => {
    const lines: string[] = [];
    lines.push(`任务：${preset.label}。`);
    lines.push("今日课程：");
    if (sessions.length === 0) lines.push("（无）");
    for (const s of sessions) {
      lines.push(`- ${s.startTime} ${s.subjectName ?? ""} ${s.className ?? ""} 教案：${s.lessonTitle ?? "未关联"} 准备状态：${s.prepStatus}`);
    }
    lines.push("今日待办：");
    if (tasks.length === 0) lines.push("（无）");
    for (const t of tasks) lines.push(`- [${t.category}] ${t.title}${t.dueAt ? `（截止 ${t.dueAt}）` : ""}`);
    lines.push("请用简洁的中文条目给出整理结果，不要编造不存在的课程与任务。");
    return [
      { role: "system", content: "你是教师工作助手，基于教师本人提供的工作数据做整理与建议，不替教师做决定。" },
      { role: "user", content: lines.join("\n") },
    ];
  }, [preset, sessions, tasks]);

  useEffect(() => {
    if (!open) return;
    setPreview(null);
    setResult(null);
    setError(null);
    void (async () => {
      try {
        const list = await core.aiProviderList();
        setProviders(list);
        const def = list.find((p) => p.isDefault) ?? list[0];
        if (def) setProviderId(def.id);
      } catch (e) {
        setError(errText(e, "读取 AI 服务商失败"));
      }
    })();
  }, [open ]);

  async function doPreview() {
    if (!providerId) { setError("请先在「设置」里配置 AI 服务商"); return; }
    setBusy(true);
    try {
      setPreview(await core.aiChatPreview(providerId, preset.purpose, messages, containsStudent));
    } catch (e) { setError(errText(e, "生成预览失败")); }
    finally { setBusy(false); }
  }

  async function doSend() {
    if (!preview) return;
    setBusy(true);
    setError(null);
    try {
      let grantId: string | undefined;
      if (containsStudent) {
        const grant = await core.aiGrantCreate(teacherId, preset.purpose, preview.payloadHash, includeNames, 10);
        grantId = grant.id;
      }
      const reply = await core.aiChatSend(providerId, teacherId, preset.purpose, messages, containsStudent, grantId);
      setResult(reply.content);
    } catch (e) {
      setError(errText(e, "AI 调用失败（其他功能不受影响）"));
    } finally { setBusy(false); }
  }

  return (
    <Modal open={open} title={`AI 工作助手 · ${preset.label}`} onClose={onClose}>
      <ErrorBar message={error} />
      {providers.length === 0 ? (
        <p className="text-sm text-muted">尚未配置 AI 服务商。请先到「设置 → AI 服务商」添加（例如 DeepSeek），没有 AI 时其他功能照常使用。</p>
      ) : (
        <div className="space-y-3">
          <div>
            <Label>服务商 / 模型</Label>
            <select className="w-full rounded-md border border-line bg-white px-2 py-1.5 text-sm" value={providerId} onChange={(e) => { setProviderId(e.target.value); setPreview(null); }}>
              {providers.map((p) => <option key={p.id} value={p.id}>{p.name} · {p.defaultModel}{p.hasKey ? "" : "（未配密钥）"}</option>)}
            </select>
          </div>
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={containsStudent} onChange={(e) => { setContainsStudent(e.target.checked); setPreview(null); }} />
            本次内容涉及学生数据（将要求逐次授权，默认最小化、脱敏）
          </label>
          {containsStudent && (
            <label className="flex items-center gap-2 text-sm">
              <input type="checkbox" checked={includeNames} onChange={(e) => setIncludeNames(e.target.checked)} />
              授权中包含学生姓名（请谨慎，默认不包含）
            </label>
          )}
          {!preview && (
            <div className="text-right">
              <Button onClick={doPreview} disabled={busy}>预览将要发送的内容</Button>
            </div>
          )}
          {preview && (
            <>
              <div>
                <Label>实际发送内容（发给 {preview.providerName} · {preview.model}）</Label>
                <Textarea rows={9} readOnly value={preview.payloadJson} className="font-mono text-xs" />
                <div className="mt-1 text-xs text-muted">内容哈希 {preview.payloadHash.slice(0, 16)}…，授权将与该哈希绑定，内容变更需重新授权。</div>
              </div>
              {result ? (
                <div>
                  <Label>AI 返回（仅供参考，确认后请自行写入相应记录）</Label>
                  <div className="whitespace-pre-wrap rounded-md border border-line bg-paper px-3 py-2 text-sm">{result}</div>
                </div>
              ) : (
                <div className="flex justify-end gap-2">
                  <Button variant="ghost" onClick={() => setPreview(null)}>返回修改</Button>
                  <Button onClick={doSend} disabled={busy}>{containsStudent ? "授权并发送" : "确认发送"}</Button>
                </div>
              )}
            </>
          )}
        </div>
      )}
    </Modal>
  );
}
