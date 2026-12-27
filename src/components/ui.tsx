import type { ButtonHTMLAttributes, InputHTMLAttributes, ReactNode, SelectHTMLAttributes, TextareaHTMLAttributes } from "react";

export function Button(props: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: "primary" | "ghost" | "danger" }) {
  const { variant = "primary", className = "", ...rest } = props;
  const base = "inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-sm font-medium transition disabled:opacity-50 disabled:pointer-events-none";
  const styles =
    variant === "primary"
      ? "bg-pine text-white hover:bg-pine-dark"
      : variant === "danger"
        ? "bg-warn text-white hover:opacity-90"
        : "bg-transparent text-ink border border-line hover:bg-sand";
  return <button {...rest} className={`${base} ${styles} ${className}`} />;
}

export function Input(props: InputHTMLAttributes<HTMLInputElement>) {
  return <input {...props} className={`w-full rounded-md border border-line bg-white px-2.5 py-1.5 text-sm outline-none focus:border-pine ${props.className ?? ""}`} />;
}

export function Textarea(props: TextareaHTMLAttributes<HTMLTextAreaElement>) {
  return <textarea {...props} className={`w-full rounded-md border border-line bg-white px-2.5 py-1.5 text-sm outline-none focus:border-pine ${props.className ?? ""}`} />;
}

export function Select(props: SelectHTMLAttributes<HTMLSelectElement>) {
  return <select {...props} className={`rounded-md border border-line bg-white px-2 py-1.5 text-sm outline-none focus:border-pine ${props.className ?? ""}`} />;
}

export function Label({ children }: { children: ReactNode }) {
  return <label className="block text-xs font-medium text-muted mb-1">{children}</label>;
}

export function Card({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`rounded-xl border border-line bg-card shadow-sm ${className}`}>{children}</div>;
}

export function Badge({ children, tone = "default" }: { children: ReactNode; tone?: "default" | "green" | "warn" | "gray" }) {
  const styles =
    tone === "green" ? "bg-pine-light text-pine-dark" : tone === "warn" ? "bg-orange-100 text-warn" : tone === "gray" ? "bg-sand text-muted" : "bg-sand text-ink";
  return <span className={`inline-flex items-center rounded-full px-2 py-0.5 text-xs ${styles}`}>{children}</span>;
}

export function ErrorBar({ message }: { message: string | null }) {
  if (!message) return null;
  return <div className="rounded-md border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-800">{message}</div>;
}

export function OkBar({ message }: { message: string | null }) {
  if (!message) return null;
  return <div className="rounded-md border border-green-200 bg-green-50 px-3 py-2 text-sm text-pine-dark">{message}</div>;
}

export function Modal({ open, title, children, onClose }: { open: boolean; title: string; children: ReactNode; onClose: () => void }) {
  if (!open) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4" onClick={onClose}>
      <div className="max-h-[88vh] w-full max-w-2xl overflow-y-auto rounded-xl bg-card p-5 shadow-xl" onClick={(e) => e.stopPropagation()}>
        <div className="mb-3 flex items-center justify-between">
          <h3 className="text-base font-semibold">{title}</h3>
          <button className="text-muted hover:text-ink" onClick={onClose}>✕</button>
        </div>
        {children}
      </div>
    </div>
  );
}

// ---------- 日期工具 ----------
export function todayStr(): string {
  const d = new Date();
  return fmtDate(d);
}
export function fmtDate(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}
export function addDaysStr(date: string, n: number): string {
  const [y, m, d] = date.split("-").map(Number);
  const dt = new Date(y, m - 1, d + n);
  return fmtDate(dt);
}
export function isoWeekday(date: string): number {
  const [y, m, d] = date.split("-").map(Number);
  const day = new Date(y, m - 1, d).getDay(); // 0=周日
  return day === 0 ? 7 : day;
}
export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}
export function errText(e: unknown, fallback: string): string {
  if (e instanceof Error) return e.message;
  return fallback;
}
