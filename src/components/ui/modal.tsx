import { useCallback, useEffect, useState, type ReactNode } from "react";
import { X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { riskOf, type RiskNotice } from "@/lib/commands";

type ModalProps = {
  title: string;
  description?: string;
  onClose: () => void;
  /** 宽度档位：sm 480 / md 720 / lg 960。 */
  size?: "sm" | "md" | "lg";
  children: ReactNode;
  footer?: ReactNode;
};

/** 轻量弹窗：遮罩层 + 居中面板，Esc 关闭。 */
export function Modal({ title, description, onClose, size = "md", children, footer }: ModalProps) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const width = size === "sm" ? "max-w-[480px]" : size === "lg" ? "max-w-[960px]" : "max-w-[720px]";

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4" role="dialog" aria-modal="true" aria-label={title}>
      <div className={`flex max-h-[90vh] w-full ${width} flex-col rounded-xl border bg-background shadow-lg`}>
        <div className="flex items-start justify-between gap-4 border-b px-5 py-4">
          <div className="min-w-0">
            <h2 className="text-base font-semibold">{title}</h2>
            {description ? <p className="mt-1 text-xs leading-5 text-muted-foreground">{description}</p> : null}
          </div>
          <Button type="button" variant="ghost" size="icon" onClick={onClose} aria-label="关闭">
            <X className="h-4 w-4" />
          </Button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">{children}</div>
        {footer ? <div className="flex flex-wrap justify-end gap-2 border-t px-5 py-3">{footer}</div> : null}
      </div>
    </div>
  );
}

type ConfirmDialogProps = {
  /** 是否打开。必须由调用方根据“待操作对象是否存在”显式传入；未打开时不渲染任何内容。 */
  open: boolean;
  title: string;
  message: ReactNode;
  confirmLabel?: string;
  destructive?: boolean;
  busy?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
};

/** 删除、停用等不可撤销操作的二次确认。只有用户点了对应的删除/解除按钮，调用方才应把 open 置为 true。 */
export function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel = "确认",
  destructive = false,
  busy = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  if (!open) return null;
  return (
    <Modal
      title={title}
      size="sm"
      onClose={onCancel}
      footer={
        <>
          <Button type="button" variant="outline" onClick={onCancel} disabled={busy}>
            取消
          </Button>
          <Button type="button" variant={destructive ? "destructive" : "default"} onClick={onConfirm} disabled={busy}>
            {busy ? "处理中…" : confirmLabel}
          </Button>
        </>
      }
    >
      <div className="text-sm leading-6 text-muted-foreground">{message}</div>
    </Modal>
  );
}

type NoticeProps = { error: string | null; message: string | null };

type RiskDialogProps = {
  open: boolean;
  risk: RiskNotice | null;
  busy?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
};

/** 风险确认：操作可以做，但会波及其他数据。把“做什么、影响几条、能否撤销、推荐做法”讲清楚，教师确认后才继续。 */
export function RiskDialog({ open, risk, busy = false, onConfirm, onCancel }: RiskDialogProps) {
  if (!open || !risk) return null;
  return (
    <Modal
      title="继续之前请确认"
      size="sm"
      onClose={onCancel}
      footer={
        <>
          <Button type="button" variant="outline" onClick={onCancel} disabled={busy}>
            取消
          </Button>
          <Button type="button" variant="destructive" onClick={onConfirm} disabled={busy}>
            {busy ? "处理中…" : "仍然继续"}
          </Button>
        </>
      }
    >
      <p className="text-sm leading-6 text-foreground">{risk.summary}</p>
      {risk.impact.length ? (
        <ul className="mt-3 list-disc space-y-1 pl-5 text-sm leading-6 text-muted-foreground">
          {risk.impact.map((item, index) => (
            <li key={index}>{item}</li>
          ))}
        </ul>
      ) : null}
      <p className="mt-3 text-xs leading-5 text-muted-foreground">
        {risk.reversible ? "确认之后仍然可以恢复。" : "这一步不能撤销。"}
      </p>
      {risk.advice ? (
        <p className="mt-2 rounded-md border bg-muted/40 px-3 py-2 text-xs leading-5 text-muted-foreground">{risk.advice}</p>
      ) : null}
    </Modal>
  );
}

/** 教师在风险确认里点了取消：什么都没发生，调用方不要当成错误显示。 */
export class RiskCancelled extends Error {
  constructor() {
    super("已取消");
    this.name = "RiskCancelled";
  }
}

/**
 * 风险确认流程：先不带 force 执行；本地核心返回风险说明时弹窗等教师确认，确认后带 force 再执行一次。
 * 教师取消时抛出 RiskCancelled，调用方按“没有发生任何事”处理。
 */
export function useRiskConfirm() {
  // pending 保存：给教师看的风险说明、确认后要执行的函数、取消时要通知的函数。
  const [pending, setPending] = useState<{ risk: RiskNotice; confirm: () => void; cancel: () => void } | null>(null);
  const [busy, setBusy] = useState(false);

  const withRisk = useCallback(
    (action: (force: boolean) => Promise<unknown>): Promise<unknown> =>
      new Promise((resolve, reject) => {
        void Promise.resolve()
          .then(() => action(false))
          .then(resolve, (cause: unknown) => {
            const risk = riskOf(cause);
            if (!risk) {
              reject(cause);
              return;
            }
            setPending({
              risk,
              confirm: () => {
                setBusy(true);
                void action(true).then(
                  (value) => {
                    setBusy(false);
                    setPending(null);
                    resolve(value);
                  },
                  (error: unknown) => {
                    setBusy(false);
                    setPending(null);
                    reject(error);
                  },
                );
              },
              cancel: () => {
                setPending(null);
                reject(new RiskCancelled());
              },
            });
          });
      }),
    [],
  );

  const dialog = (
    <RiskDialog
      open={pending !== null}
      risk={pending?.risk ?? null}
      busy={busy}
      onConfirm={() => pending?.confirm()}
      onCancel={() => pending?.cancel()}
    />
  );
  return { withRisk, dialog };
}

/** 页面顶部的一条提示：错误红色、成功绿色；都没有时不占位。 */
export function Notice({ error, message }: NoticeProps) {
  if (!error && !message) return null;
  return (
    <div
      className={
        error
          ? "mt-5 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive"
          : "mt-5 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-700"
      }
      role={error ? "alert" : "status"}
    >
      {error ?? message}
    </div>
  );
}

/** 把任意异常转成给教师看的一句话。 */
export function asErrorText(cause: unknown, fallback: string): string {
  if (cause && typeof cause === "object" && "message" in cause && typeof (cause as { message?: unknown }).message === "string") {
    return (cause as { message: string }).message;
  }
  return fallback;
}
