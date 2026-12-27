import type { ReactNode } from "react";
import {
  Archive,
  BookOpen,
  Bot,
  CalendarDays,
  Database,
  GraduationCap,
  Home,
  LayoutDashboard,
  Moon,
  Paperclip,
  Presentation,
  ShieldCheck,
  Sparkles,
  Sun,
  UsersRound,
  WifiOff,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { cn } from "@/lib/utils";

export type PageId =
  | "today"
  | "schedule"
  | "library"
  | "lesson"
  | "ai"
  | "workstation"
  | "attachments"
  | "admin"
  | "openlesson"
  | "growth"
  | "security"
  | "system";

type AppShellProps = {
  children: ReactNode;
  theme: "light" | "dark";
  onToggleTheme: () => void;
  activePage: PageId;
  onNavigate: (page: PageId) => void;
  teacherName: string | null;
};

const activeNavigation = [
  { id: "today" as const, label: "今日工作台", icon: Home },
  { id: "schedule" as const, label: "课程表", icon: CalendarDays },
  { id: "library" as const, label: "教材与教案", icon: BookOpen },
  { id: "ai" as const, label: "AI 设置", icon: Bot },
  { id: "workstation" as const, label: "教师与班级", icon: UsersRound },
  { id: "attachments" as const, label: "附件中心", icon: Paperclip },
  { id: "admin" as const, label: "行政事务", icon: Archive },
  { id: "openlesson" as const, label: "公开课工作台", icon: Presentation },
  { id: "growth" as const, label: "成长记录", icon: Sparkles },
  { id: "security" as const, label: "数据安全", icon: ShieldCheck },
  { id: "system" as const, label: "系统状态", icon: LayoutDashboard },
];

const futureNavigation: { label: string; icon: typeof Archive; phase: string }[] = [];

const PAGE_TITLE: Record<PageId, string> = {
  today: "今日工作台",
  schedule: "课程表",
  library: "教材与教案",
  lesson: "课程工作区",
  ai: "AI 设置",
  workstation: "教师与班级",
  attachments: "附件中心",
  admin: "行政事务",
  openlesson: "公开课工作台",
  growth: "成长记录",
  security: "数据安全",
  system: "本地核心",
};

export function AppShell({
  children,
  theme,
  onToggleTheme,
  activePage,
  onNavigate,
  teacherName,
}: AppShellProps) {
  return (
    <div className="flex h-screen overflow-hidden bg-background">
      <aside className="flex w-[248px] shrink-0 flex-col border-r bg-card/80">
        <div className="flex h-[76px] items-center gap-3 px-5">
          <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-primary font-serif text-xl font-bold text-primary-foreground shadow-soft">知</div>
          <div>
            <div className="flex items-baseline gap-2">
              <span className="text-lg font-semibold tracking-wide">知师</span>
              <span className="text-[10px] font-semibold tracking-[0.2em] text-muted-foreground">ZHISHI</span>
            </div>
            <p className="mt-0.5 text-xs text-muted-foreground">教师个人工作站</p>
          </div>
        </div>
        <Separator />

        <nav aria-label="主导航" className="flex-1 space-y-1 overflow-y-auto px-3 py-5">
          <p className="mb-2 px-3 text-[11px] font-medium uppercase tracking-[0.16em] text-muted-foreground">日常工作</p>
          {activeNavigation.filter((item) => ["today", "schedule", "library", "ai"].includes(item.id)).map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              type="button"
              onClick={() => onNavigate(id)}
              aria-current={activePage === id ? "page" : undefined}
              className={cn(
                "flex h-11 w-full items-center gap-3 rounded-lg px-3 text-left text-sm transition-colors",
                activePage === id
                  ? "bg-primary font-medium text-primary-foreground shadow-sm"
                  : "text-muted-foreground hover:bg-secondary hover:text-foreground",
              )}
            >
              <Icon className="h-[18px] w-[18px]" aria-hidden="true" />
              <span className="flex-1">{label}</span>
              {activePage === id ? <span className="h-1.5 w-1.5 rounded-full bg-primary-foreground/80" /> : null}
            </button>
          ))}

          <p className="mb-2 mt-7 px-3 text-[11px] font-medium uppercase tracking-[0.16em] text-muted-foreground">基础数据与记录</p>
          {activeNavigation.filter((item) => !["today", "schedule", "library", "ai"].includes(item.id)).map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              type="button"
              onClick={() => onNavigate(id)}
              aria-current={activePage === id ? "page" : undefined}
              className={cn(
                "flex h-11 w-full items-center gap-3 rounded-lg px-3 text-left text-sm transition-colors",
                activePage === id
                  ? "bg-primary font-medium text-primary-foreground shadow-sm"
                  : "text-muted-foreground hover:bg-secondary hover:text-foreground",
              )}
            >
              <Icon className="h-[18px] w-[18px]" aria-hidden="true" />
              <span className="flex-1">{label}</span>
              {activePage === id ? <span className="h-1.5 w-1.5 rounded-full bg-primary-foreground/80" /> : null}
            </button>
          ))}

          <p className="mb-2 mt-7 px-3 text-[11px] font-medium uppercase tracking-[0.16em] text-muted-foreground">规划中模块</p>
          {futureNavigation.length === 0 ? (
            <p className="px-3 text-[11px] leading-4 text-muted-foreground/80">
              P0、P1、第二阶段功能均已进场；后续见 docs
            </p>
          ) : (
            futureNavigation.map(({ label, icon: Icon, phase }) => (
              <button
                key={label}
                type="button"
                disabled
                title={`${label}将在对应里程碑验收后开放`}
                className="flex h-11 w-full cursor-not-allowed items-center gap-3 rounded-lg px-3 text-left text-sm text-muted-foreground/55"
              >
                <Icon className="h-[18px] w-[18px]" aria-hidden="true" />
                <span className="flex-1">{label}</span>
                <span className="text-[10px]">{phase}</span>
              </button>
            ))
          )}
        </nav>

        <div className="p-4">
          <div className="rounded-xl border bg-secondary/55 p-3.5">
            <div className="flex items-center gap-2 text-xs font-medium text-secondary-foreground"><WifiOff className="h-4 w-4 text-primary" />离线也能正常工作</div>
            <p className="mt-2 text-[11px] leading-5 text-muted-foreground">业务数据留在本机。AI 是可插拔增强，不是运行前提。</p>
          </div>
          <div className="mt-4 flex items-center gap-3 px-1">
            <div className="flex h-9 w-9 items-center justify-center rounded-full bg-secondary"><GraduationCap className="h-4 w-4 text-muted-foreground" /></div>
            <div className="min-w-0">
              <p className="truncate text-xs font-medium">{teacherName || "教师身份待初始化"}</p>
              <p className="mt-0.5 text-[11px] text-muted-foreground">{teacherName ? "本地教师身份已启用" : "请先完成本地建档"}</p>
            </div>
          </div>
        </div>
      </aside>

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-[76px] shrink-0 items-center justify-between border-b bg-background/90 px-7">
          <div className="flex items-center gap-2 text-sm">
            <Database className="h-4 w-4 text-primary" aria-hidden="true" />
            <span className="font-medium">{PAGE_TITLE[activePage]}</span>
            <span className="text-muted-foreground">/</span>
            <span className="text-muted-foreground">MVP 0.1</span>
          </div>
          <Button type="button" variant="ghost" size="icon" onClick={onToggleTheme} aria-label={theme === "light" ? "切换到深色模式" : "切换到浅色模式"} title={theme === "light" ? "切换到深色模式" : "切换到浅色模式"}>
            {theme === "light" ? <Moon className="h-[18px] w-[18px]" /> : <Sun className="h-[18px] w-[18px]" />}
          </Button>
        </header>
        <main className="min-h-0 flex-1 overflow-y-auto">{children}</main>
      </div>
    </div>
  );
}
