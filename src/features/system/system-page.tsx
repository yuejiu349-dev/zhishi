import {
  AlertCircle,
  ArrowRight,
  CheckCircle2,
  Database,
  FileKey2,
  HardDrive,
  LockKeyhole,
  RefreshCw,
  ServerCog,
  ShieldCheck,
  UsersRound,
} from "lucide-react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Separator } from "@/components/ui/separator";
import { Skeleton } from "@/components/ui/skeleton";
import { AiSettings } from "./ai-settings";
import { useAppInfo } from "./use-app-info";

export function SystemPage() {
  const { info, error, loading, refresh } = useAppInfo();
  const connected = info !== null && error === null;

  return (
    <div className="animate-enter mx-auto max-w-[1180px] px-7 py-8">
      <section className="flex items-end justify-between gap-6">
        <div>
          <Badge variant="secondary" className="mb-3">MVP 0.1 · 核心工作站</Badge>
          <h1 className="text-balance text-[28px] font-semibold tracking-tight">本地核心状态</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            先确认数据底座和命令边界可靠，再逐步开放教师、班级与教学工作。
          </p>
        </div>
        <Button type="button" variant="outline" onClick={() => void refresh()} disabled={loading}>
          <RefreshCw className={loading ? "h-4 w-4 animate-spin" : "h-4 w-4"} aria-hidden="true" />
          {loading ? "正在检测" : "重新检测"}
        </Button>
      </section>

      {error && !loading ? (
        <Alert className="mt-6 pr-5">
          <div className="flex gap-3">
            <AlertCircle className="mt-0.5 h-5 w-5 shrink-0 text-destructive" aria-hidden="true" />
            <div className="min-w-0 flex-1">
              <AlertTitle>本地核心尚未连通</AlertTitle>
              <AlertDescription>
                <p className="break-words">{error.message}</p>
                {error.hint ? <p className="mt-1">{error.hint}</p> : null}
                <p className="mt-2 font-mono text-xs text-destructive/80">{error.code}</p>
              </AlertDescription>
            </div>
            <Button type="button" variant="outline" size="sm" onClick={() => void refresh()} className="shrink-0 bg-card">
              重试
            </Button>
          </div>
        </Alert>
      ) : null}

      <section className="mt-6 grid grid-cols-[minmax(0,1.65fr)_minmax(300px,1fr)] gap-5">
        <Card className="relative overflow-hidden">
          <div className="surface-grid absolute inset-y-0 right-0 w-2/5 opacity-40 [mask-image:linear-gradient(to_left,black,transparent)]" />
          <CardHeader className="relative pb-4">
            <div className="flex items-start justify-between gap-4">
              <div className="flex items-center gap-3">
                <div className="flex h-11 w-11 items-center justify-center rounded-xl bg-primary/10 text-primary">
                  <ServerCog className="h-5 w-5" aria-hidden="true" />
                </div>
                <div>
                  <CardTitle className="text-base">受控命令通道</CardTitle>
                  <CardDescription className="mt-1.5">前端仅通过 Tauri Commands 访问本地核心</CardDescription>
                </div>
              </div>
              {loading ? (
                <Skeleton className="h-6 w-20 rounded-full" />
              ) : (
                <Badge variant={connected ? "success" : "warning"}>
                  {connected ? "连接正常" : "等待接入"}
                </Badge>
              )}
            </div>
          </CardHeader>
          <CardContent className="relative">
            {loading && !info ? (
              <div className="grid grid-cols-3 gap-3 py-2">
                <Skeleton className="h-[86px]" />
                <Skeleton className="h-[86px]" />
                <Skeleton className="h-[86px]" />
              </div>
            ) : info ? (
              <div className="grid grid-cols-3 gap-3 py-2">
                <div className="rounded-lg border bg-background/70 p-4">
                  <p className="text-xs text-muted-foreground">应用版本</p>
                  <p className="mt-2 font-mono text-lg font-semibold">v{info.version}</p>
                </div>
                <div className="rounded-lg border bg-background/70 p-4">
                  <p className="text-xs text-muted-foreground">数据结构版本</p>
                  <p className="mt-2 font-mono text-lg font-semibold">v{info.schema_version}</p>
                </div>
                <div className="rounded-lg border bg-background/70 p-4">
                  <p className="text-xs text-muted-foreground">数据库加密</p>
                  <p className="mt-2 flex items-center gap-1.5 text-lg font-semibold">
                    <LockKeyhole className="h-4 w-4 text-primary" aria-hidden="true" />
                    {info.encrypted ? "已启用" : "未启用"}
                  </p>
                </div>
              </div>
            ) : (
              <div className="rounded-lg border border-dashed bg-background/50 px-5 py-6 text-sm leading-6 text-muted-foreground">
                没有读取到应用信息。此状态不会生成模拟数据，也不会把失败显示为成功。
              </div>
            )}
            <Separator className="my-5" />
            <div className="flex items-center justify-between gap-4 text-xs text-muted-foreground">
              <span className="flex items-center gap-2">
                <HardDrive className="h-4 w-4" aria-hidden="true" />
                数据位置由本机核心统一管理
              </span>
              <span>前端无直连数据通道</span>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="pb-4">
            <CardTitle className="text-base">启动顺序</CardTitle>
            <CardDescription>每一层通过验收后再开放下一层</CardDescription>
          </CardHeader>
          <CardContent className="space-y-1">
            <Milestone
              icon={Database}
              step="T1"
              title="本地数据中心"
              description="SQLCipher、迁移、事务与历史保护"
              status={connected ? "核心已响应" : "等待核心"}
              active={connected}
            />
            <Milestone
              icon={ShieldCheck}
              step="T2"
              title="壳与命令边界"
              description="统一信封、错误传递、受控调用"
              status={connected ? "基础命令已连通" : "当前联调"}
              active={connected}
            />
            <Milestone
              icon={UsersRound}
              step="T3"
              title="教师与班级"
              description="教师建档、工作空间和班级"
              status={connected ? "建档与建班已开放" : "等待核心"}
              active={connected}
              last
            />
          </CardContent>
        </Card>
      </section>

      <section className="mt-5 grid grid-cols-3 gap-5">
        <PrincipleCard
          icon={HardDrive}
          title="本地优先"
          description="备课、班级与档案读写不依赖网络，重启后仍由本地数据库持久保存。"
        />
        <PrincipleCard
          icon={FileKey2}
          title="数据归教师"
          description="本机密钥受系统保护；迁移使用独立口令，AI 密钥不进入备份包。"
        />
        <PrincipleCard
          icon={CheckCircle2}
          title="失败要可见"
          description="非法输入、越权和损坏必须明确报错，绝不以静默失败换取表面流畅。"
        />
      </section>

      <AiSettings />

      <footer className="mt-7 flex items-center justify-between text-[11px] text-muted-foreground">
        <span>知师 ZHISHI · 本地优先的教师个人工作站</span>
        <span className="flex items-center gap-1.5">
          无 AI 不影响核心业务
          <ArrowRight className="h-3 w-3" aria-hidden="true" />
          AI 能力将在 0.3 接入
        </span>
      </footer>
    </div>
  );
}

type MilestoneProps = {
  icon: typeof Database;
  step: string;
  title: string;
  description: string;
  status: string;
  active: boolean;
  last?: boolean;
};

function Milestone({ icon: Icon, step, title, description, status, active, last = false }: MilestoneProps) {
  return (
    <div className="relative flex gap-3 py-3">
      {!last ? <div className="absolute bottom-[-6px] left-[15px] top-[48px] w-px bg-border" /> : null}
      <div className={active ? "z-10 flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-primary/10 text-primary" : "z-10 flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-muted text-muted-foreground"}>
        {active ? <CheckCircle2 className="h-4 w-4" /> : <Icon className="h-4 w-4" />}
      </div>
      <div className="min-w-0 flex-1">
        <div className="flex items-center justify-between gap-2">
          <p className="text-sm font-medium"><span className="mr-2 font-mono text-[11px] text-muted-foreground">{step}</span>{title}</p>
        </div>
        <p className="mt-1 text-[11px] leading-4 text-muted-foreground">{description}</p>
        <p className={active ? "mt-1.5 text-[11px] font-medium text-primary" : "mt-1.5 text-[11px] text-muted-foreground"}>{status}</p>
      </div>
    </div>
  );
}

type PrincipleCardProps = {
  icon: typeof Database;
  title: string;
  description: string;
};

function PrincipleCard({ icon: Icon, title, description }: PrincipleCardProps) {
  return (
    <Card className="shadow-none">
      <CardContent className="p-5">
        <Icon className="h-5 w-5 text-primary" aria-hidden="true" />
        <h2 className="mt-4 text-sm font-semibold">{title}</h2>
        <p className="mt-2 text-xs leading-5 text-muted-foreground">{description}</p>
      </CardContent>
    </Card>
  );
}
