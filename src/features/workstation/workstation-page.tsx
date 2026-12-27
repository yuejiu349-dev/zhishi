import { useState, type FormEvent } from "react";
import {
  AlertCircle,
  BookOpenCheck,
  Building2,
  CheckCircle2,
  ChevronRight,
  GraduationCap,
  LoaderCircle,
  Plus,
  RefreshCw,
  School,
  UserRound,
  UsersRound,
} from "lucide-react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { core, CoreCommandError } from "@/lib/commands";
import type { AcademicYear, ClassRoom, Teacher, Workspace } from "@/types/contracts";
import { RelationshipsPanel } from "./relationships-panel";
import { StudentsPanel } from "./students-panel";
import { LessonsPanel } from "./lessons-panel";
import { useWorkstation } from "./use-workstation";

export function WorkstationPage({
  onTeacherChange,
}: {
  onTeacherChange: (teacher: Teacher | null) => void;
}) {
  const data = useWorkstation(onTeacherChange);

  if (data.loading && !data.teacher) {
    return <PageLoading />;
  }

  return (
    <div className="animate-enter mx-auto max-w-[1240px] px-7 py-8">
      {data.error ? <PageError error={data.error} onRetry={() => void data.reload()} /> : null}
      {!data.teacher && !data.loading ? (
        <Onboarding onSaved={async () => data.reload()} />
      ) : data.teacher ? (
        <>
          <section className="flex items-end justify-between gap-6">
            <div>
              <Badge variant="secondary" className="mb-3">MVP 0.1 · T3–T5 核心链路</Badge>
              <h1 className="text-[28px] font-semibold tracking-tight">教师与班级</h1>
              <p className="mt-2 text-sm leading-6 text-muted-foreground">
                建立个人身份与真实班级，所有内容直接写入本机加密数据库。
              </p>
            </div>
            <Button variant="outline" onClick={() => void data.reload()} disabled={data.loading}>
              <RefreshCw className={data.loading ? "h-4 w-4 animate-spin" : "h-4 w-4"} />
              刷新
            </Button>
          </section>

          <section className="mt-6 grid grid-cols-3 gap-4">
            <StatCard icon={UserRound} label="当前教师" value={data.teacher.name} detail={data.teacher.title || "职称未填写"} />
            <StatCard icon={UsersRound} label="有效班级" value={String(data.classes.filter((item) => item.status === "active").length)} detail={`${data.students.filter((item) => item.currentClassId).length} 名当前在读学生`} />
            <StatCard icon={BookOpenCheck} label="工作空间" value={String(data.workspaces.length)} detail="由个人、班级和学校派生" />
          </section>

          <section className="mt-5 grid grid-cols-[minmax(300px,0.85fr)_minmax(440px,1.4fr)] gap-5">
            <div className="space-y-5">
              <TeacherForm teacher={data.teacher} onSaved={async () => data.reload()} />
              <SchoolForm
                key={data.workspaces.find((item) => item.scopeType === "school")?.scopeId || "new-school"}
                workspace={data.workspaces.find((item) => item.scopeType === "school") || null}
                onSaved={async () => data.reload()}
              />
            </div>
            <div className="space-y-5">
              <ClassForm years={data.years} onSaved={async () => data.reload()} />
              <ClassList classes={data.classes} years={data.years} />
            </div>
          </section>

          <RelationshipsPanel
            teacher={data.teacher}
            classes={data.classes}
            semesters={data.semesters}
            subjects={data.subjects}
            assignments={data.teachingAssignments}
            roles={data.classRoles}
            onChanged={async () => data.reload()}
          />

          <StudentsPanel
            classes={data.classes}
            semesters={data.semesters}
            students={data.students}
            onChanged={async () => data.reload()}
          />

          <LessonsPanel
            subjects={data.subjects}
            classes={data.classes}
            semesters={data.semesters}
            onChanged={async () => data.reload()}
          />

          <section className="mt-7">
            <div className="mb-4 flex items-end justify-between">
              <div>
                <h2 className="text-lg font-semibold">工作空间</h2>
                <p className="mt-1 text-xs text-muted-foreground">直接读取 v_workspaces，不维护重复的空间副本</p>
              </div>
              <Badge variant="outline">{data.semesters.find((item) => item.isCurrent)?.name || "学期未设置"}</Badge>
            </div>
            <WorkspaceGrid workspaces={data.workspaces} />
          </section>
        </>
      ) : null}
    </div>
  );
}

function Onboarding({ onSaved }: { onSaved: () => Promise<void> }) {
  const [name, setName] = useState("");
  const [title, setTitle] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<CoreCommandError | null>(null);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    try {
      await core.teacherUpdate(name, title);
      await onSaved();
    } catch (cause) {
      setError(cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "建档失败"));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="mx-auto max-w-[820px] py-8">
      <div className="mb-8 text-center">
        <div className="mx-auto flex h-14 w-14 items-center justify-center rounded-2xl bg-primary text-primary-foreground shadow-soft">
          <GraduationCap className="h-7 w-7" />
        </div>
        <Badge variant="secondary" className="mt-5">首次使用 · 本地建档</Badge>
        <h1 className="mt-4 text-3xl font-semibold tracking-tight">先认识一下这位教师</h1>
        <p className="mx-auto mt-3 max-w-[540px] text-sm leading-6 text-muted-foreground">
          只收集工作所需的最少信息。建档时会同时初始化当前学年与两个学期，无需联网，也不会创建云端账号。
        </p>
      </div>
      <Card>
        <CardHeader>
          <CardTitle className="text-lg">教师身份</CardTitle>
          <CardDescription>姓名用于个人工作空间；职称可以稍后再补充。</CardDescription>
        </CardHeader>
        <CardContent>
          {error ? <FormError error={error} /> : null}
          <form onSubmit={(event) => void submit(event)} className="space-y-5">
            <div className="grid grid-cols-2 gap-5">
              <div>
                <Label htmlFor="onboard-name">姓名 <span className="text-destructive">*</span></Label>
                <Input id="onboard-name" value={name} onChange={(event) => setName(event.target.value)} placeholder="例如：张明" maxLength={40} required autoFocus />
              </div>
              <div>
                <Label htmlFor="onboard-title">职称</Label>
                <Input id="onboard-title" value={title} onChange={(event) => setTitle(event.target.value)} placeholder="例如：一级教师（可选）" maxLength={40} />
              </div>
            </div>
            <div className="flex items-center justify-between border-t pt-5">
              <p className="text-xs text-muted-foreground">数据仅保存在本机 SQLCipher 数据库中</p>
              <Button type="submit" disabled={submitting || !name.trim()}>
                {submitting ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <ChevronRight className="h-4 w-4" />}
                {submitting ? "正在建档" : "完成建档"}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>
    </div>
  );
}

function TeacherForm({ teacher, onSaved }: { teacher: Teacher; onSaved: () => Promise<void> }) {
  const [name, setName] = useState(teacher.name);
  const [title, setTitle] = useState(teacher.title || "");
  const [submitting, setSubmitting] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState<CoreCommandError | null>(null);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    setMessage("");
    try {
      const updated = await core.teacherUpdate(name, title);
      setName(updated.name);
      setTitle(updated.title || "");
      setMessage("教师信息已保存");
      await onSaved();
    } catch (cause) {
      setError(cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "保存失败"));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <Card>
      <CardHeader className="pb-4">
        <CardTitle className="flex items-center gap-2 text-base"><UserRound className="h-4 w-4 text-primary" />教师信息</CardTitle>
        <CardDescription>本地身份与教师业务记录使用同一 ID</CardDescription>
      </CardHeader>
      <CardContent>
        {error ? <FormError error={error} /> : null}
        <form onSubmit={(event) => void submit(event)} className="space-y-4">
          <div>
            <Label htmlFor="teacher-name">姓名</Label>
            <Input id="teacher-name" value={name} onChange={(event) => setName(event.target.value)} maxLength={40} required />
          </div>
          <div>
            <Label htmlFor="teacher-title">职称</Label>
            <Input id="teacher-title" value={title} onChange={(event) => setTitle(event.target.value)} maxLength={40} placeholder="可选" />
          </div>
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs text-primary">{message}</span>
            <Button type="submit" size="sm" disabled={submitting || !name.trim()}>
              {submitting ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <CheckCircle2 className="h-4 w-4" />}
              保存
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}

function SchoolForm({ workspace, onSaved }: { workspace: Workspace | null; onSaved: () => Promise<void> }) {
  const [name, setName] = useState(workspace?.label || "");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<CoreCommandError | null>(null);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    try {
      await core.schoolUpsert(name, undefined, workspace?.scopeId);
      await onSaved();
    } catch (cause) {
      setError(cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "学校保存失败"));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <Card>
      <CardHeader className="pb-4">
        <CardTitle className="flex items-center gap-2 text-base"><Building2 className="h-4 w-4 text-primary" />学校空间</CardTitle>
        <CardDescription>用于存放校级共享资料；任职历史将在后续单独维护</CardDescription>
      </CardHeader>
      <CardContent>
        {error ? <FormError error={error} /> : null}
        <form onSubmit={(event) => void submit(event)}>
          <Label htmlFor="school-name">学校名称</Label>
          <div className="flex gap-2">
            <Input id="school-name" value={name} onChange={(event) => setName(event.target.value)} maxLength={100} placeholder="输入学校全称" required />
            <Button type="submit" variant="secondary" className="shrink-0" disabled={submitting || !name.trim()}>
              {submitting ? <LoaderCircle className="h-4 w-4 animate-spin" /> : workspace ? <CheckCircle2 className="h-4 w-4" /> : <Plus className="h-4 w-4" />}
              {workspace ? "更新" : "添加"}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}

function ClassForm({ years, onSaved }: { years: AcademicYear[]; onSaved: () => Promise<void> }) {
  const current = years.find((year) => year.isCurrent) || years[0];
  const [yearId, setYearId] = useState(current?.id || "");
  const [grade, setGrade] = useState("初三");
  const [name, setName] = useState("");
  const [classNo, setClassNo] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const selectedYearId = years.some((year) => year.id === yearId) ? yearId : current?.id || "";

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    try {
      await core.classCreate({
        academicYearId: selectedYearId,
        name,
        grade,
        classNo: classNo ? Number(classNo) : undefined,
      });
      setName("");
      setClassNo("");
      await onSaved();
    } catch (cause) {
      setError(cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "班级创建失败"));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <Card>
      <CardHeader className="pb-4">
        <CardTitle className="flex items-center gap-2 text-base"><Plus className="h-4 w-4 text-primary" />创建班级</CardTitle>
        <CardDescription>班级属于学年；同名班级由数据库唯一约束兜底</CardDescription>
      </CardHeader>
      <CardContent>
        {error ? <FormError error={error} /> : null}
        <form onSubmit={(event) => void submit(event)}>
          <div className="grid grid-cols-4 gap-3">
            <div>
              <Label htmlFor="class-year">学年</Label>
              <select id="class-year" value={selectedYearId} onChange={(event) => setYearId(event.target.value)} className="h-10 w-full rounded-lg border border-input bg-background px-2 text-sm outline-none focus:ring-2 focus:ring-ring/30" required>
                {years.map((year) => <option key={year.id} value={year.id}>{year.name}</option>)}
              </select>
            </div>
            <div>
              <Label htmlFor="class-grade">年级</Label>
              <select id="class-grade" value={grade} onChange={(event) => setGrade(event.target.value)} className="h-10 w-full rounded-lg border border-input bg-background px-2 text-sm outline-none focus:ring-2 focus:ring-ring/30">
                <option>初一</option><option>初二</option><option>初三</option>
              </select>
            </div>
            <div>
              <Label htmlFor="class-no">班号</Label>
              <Input id="class-no" type="number" min={1} step={1} value={classNo} onChange={(event) => setClassNo(event.target.value)} placeholder="如 2" />
            </div>
            <div>
              <Label htmlFor="class-name">班级名称</Label>
              <Input id="class-name" value={name} onChange={(event) => setName(event.target.value)} maxLength={60} placeholder="初三（2）班" required />
            </div>
          </div>
          <div className="mt-4 flex justify-end">
            <Button type="submit" size="sm" disabled={submitting || !selectedYearId || !name.trim()}>
              {submitting ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Plus className="h-4 w-4" />}
              创建并落库
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}

function ClassList({ classes, years }: { classes: ClassRoom[]; years: AcademicYear[] }) {
  return (
    <Card>
      <CardHeader className="pb-3">
        <div className="flex items-center justify-between">
          <div>
            <CardTitle className="text-base">班级列表</CardTitle>
            <CardDescription className="mt-1">学生数来自在读班级历史，不在班级表存冗余计数</CardDescription>
          </div>
          <Badge variant="secondary">{classes.length} 个</Badge>
        </div>
      </CardHeader>
      <CardContent>
        {classes.length === 0 ? (
          <div className="rounded-lg border border-dashed px-5 py-7 text-center text-sm text-muted-foreground">尚未创建班级。先在上方建立第一个真实班级。</div>
        ) : (
          <div className="overflow-hidden rounded-lg border">
            <table className="w-full text-left text-sm">
              <thead className="bg-muted/60 text-xs text-muted-foreground">
                <tr><th className="px-4 py-3 font-medium">班级</th><th className="px-3 py-3 font-medium">学年</th><th className="px-3 py-3 font-medium">学生</th><th className="px-3 py-3 font-medium">班主任</th><th className="px-4 py-3 text-right font-medium">状态</th></tr>
              </thead>
              <tbody className="divide-y bg-card">
                {classes.map((item) => (
                  <tr key={item.id}>
                    <td className="px-4 py-3"><p className="font-medium">{item.name}</p><p className="mt-0.5 text-[11px] text-muted-foreground">{item.grade}{item.classNo ? ` · ${item.classNo} 班` : ""}</p></td>
                    <td className="px-3 py-3 text-xs text-muted-foreground">{years.find((year) => year.id === item.academicYearId)?.name || item.academicYearId}</td>
                    <td className="px-3 py-3">{item.studentCount}</td>
                    <td className="px-3 py-3 text-xs">{item.headTeacherName || <span className="text-muted-foreground">未设置</span>}</td>
                    <td className="px-4 py-3 text-right"><Badge variant={item.status === "active" ? "success" : "secondary"}>{item.status === "active" ? "在读" : item.status}</Badge></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </CardContent>
    </Card>
  );
}

function WorkspaceGrid({ workspaces }: { workspaces: Workspace[] }) {
  if (workspaces.length === 0) return null;
  return (
    <div className="grid grid-cols-3 gap-4">
      {workspaces.map((workspace) => {
        const Icon = workspace.scopeType === "personal" ? UserRound : workspace.scopeType === "class" ? UsersRound : School;
        return (
          <div key={`${workspace.scopeType}:${workspace.scopeId}`} className="flex items-center gap-3 rounded-xl border bg-card p-4 shadow-sm">
            <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"><Icon className="h-5 w-5" /></div>
            <div className="min-w-0"><p className="truncate text-sm font-medium">{workspace.label}</p><p className="mt-1 text-[11px] text-muted-foreground">{workspace.kindLabel} · {workspace.scopeType}</p></div>
          </div>
        );
      })}
    </div>
  );
}

function StatCard({ icon: Icon, label, value, detail }: { icon: typeof UserRound; label: string; value: string; detail: string }) {
  return (
    <Card className="shadow-none"><CardContent className="flex items-center gap-4 p-5"><div className="flex h-10 w-10 items-center justify-center rounded-lg bg-secondary text-primary"><Icon className="h-5 w-5" /></div><div className="min-w-0"><p className="text-xs text-muted-foreground">{label}</p><p className="mt-1 truncate text-xl font-semibold">{value}</p><p className="mt-1 truncate text-[11px] text-muted-foreground">{detail}</p></div></CardContent></Card>
  );
}

function FormError({ error }: { error: CoreCommandError }) {
  return <div role="alert" className="mb-4 rounded-lg border border-destructive/25 bg-destructive/5 px-3 py-2.5 text-xs leading-5 text-destructive">{error.message}<span className="ml-2 font-mono opacity-70">{error.code}</span></div>;
}

function PageError({ error, onRetry }: { error: CoreCommandError; onRetry: () => void }) {
  return <Alert className="mb-5"><AlertCircle className="h-4 w-4 text-destructive" /><AlertTitle>本地数据读取失败</AlertTitle><AlertDescription className="flex items-center justify-between gap-4"><span>{error.message}（{error.code}）</span><Button variant="outline" size="sm" onClick={onRetry}>重试</Button></AlertDescription></Alert>;
}

function PageLoading() {
  return <div className="mx-auto max-w-[1180px] space-y-5 px-7 py-8"><Skeleton className="h-20" /><div className="grid grid-cols-3 gap-4"><Skeleton className="h-24" /><Skeleton className="h-24" /><Skeleton className="h-24" /></div><Skeleton className="h-[360px]" /></div>;
}
