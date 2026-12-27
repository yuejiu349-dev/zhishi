import { useState, type FormEvent } from "react";
import { BookOpenCheck, CalendarDays, LoaderCircle, Plus, ShieldCheck, UserCheck } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { core, CoreCommandError } from "@/lib/commands";
import type {
  ClassRole,
  ClassRoom,
  Semester,
  Subject,
  Teacher,
  TeachingAssignment,
} from "@/types/contracts";

const selectClass = "h-10 w-full rounded-lg border border-input bg-background px-2 text-sm outline-none focus:ring-2 focus:ring-ring/30";
const kindLabels = { regular: "常规任教", temporary: "临时代课", long_term_substitute: "长期代课" };
const roleLabels = { homeroom: "班主任", assistant_homeroom: "副班主任", grade_coordinator: "年级组长" };

type ActionTarget = {
  kind: "teaching" | "role";
  id: string;
  operation: "end" | "void";
  label: string;
};

export function RelationshipsPanel({
  teacher,
  classes,
  semesters,
  subjects,
  assignments,
  roles,
  onChanged,
}: {
  teacher: Teacher;
  classes: ClassRoom[];
  semesters: Semester[];
  subjects: Subject[];
  assignments: TeachingAssignment[];
  roles: ClassRole[];
  onChanged: () => Promise<void>;
}) {
  const [showHistory, setShowHistory] = useState(false);
  const [action, setAction] = useState<ActionTarget | null>(null);
  const [actionDate, setActionDate] = useState(localToday());
  const [reason, setReason] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const visibleAssignments = showHistory
    ? assignments
    : assignments.filter((item) => item.status !== "ended" && !item.voidedAt);
  const visibleRoles = showHistory
    ? roles.filter((item) => item.teacherId === teacher.id)
    : roles.filter((item) => item.teacherId === teacher.id && item.status !== "ended" && !item.voidedAt);

  function beginAction(target: ActionTarget, startDate: string, semesterId: string) {
    const semester = semesters.find((item) => item.id === semesterId);
    const today = localToday();
    setAction(target);
    setActionDate(today < startDate ? startDate : semester && today > semester.endDate ? semester.endDate : today);
    setReason("");
    setError(null);
  }

  async function performAction(event: FormEvent) {
    event.preventDefault();
    if (!action) return;
    setSubmitting(true);
    setError(null);
    try {
      if (action.kind === "teaching" && action.operation === "end") {
        await core.teachingAssignEnd(action.id, actionDate);
      } else if (action.kind === "teaching") {
        await core.teachingAssignVoid(action.id, reason);
      } else if (action.operation === "end") {
        await core.classRoleAssignEnd(action.id, actionDate);
      } else {
        await core.classRoleAssignVoid(action.id, reason);
      }
      setAction(null);
      await onChanged();
    } catch (cause) {
      setError(asCommandError(cause, "关系操作失败"));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <section className="mt-7 space-y-5">
      <div className="flex items-end justify-between gap-4">
        <div>
          <Badge variant="secondary" className="mb-2">T4 · 历史保护</Badge>
          <h2 className="text-xl font-semibold tracking-tight">任教与班级管理</h2>
          <p className="mt-1 text-sm text-muted-foreground">任教必须有学科；班主任来自独立管理关系。结束与作废都不会删除历史。</p>
        </div>
        <label className="flex cursor-pointer items-center gap-2 text-xs text-muted-foreground">
          <input type="checkbox" checked={showHistory} onChange={(event) => setShowHistory(event.target.checked)} className="h-4 w-4 accent-primary" />
          显示已结束和已作废
        </label>
      </div>

      <div className="grid grid-cols-2 gap-5">
        <TeachingForm teacher={teacher} classes={classes} semesters={semesters} subjects={subjects} onSaved={onChanged} />
        <RoleForm teacher={teacher} classes={classes} semesters={semesters} onSaved={onChanged} />
      </div>

      {action ? (
        <Card className="border-primary/30 bg-primary/[0.025]">
          <CardContent className="p-5">
            <form onSubmit={(event) => void performAction(event)} className="flex items-end gap-4">
              <div className="min-w-0 flex-1">
                <p className="text-sm font-medium">{action.operation === "end" ? "结束关系" : "作废录错记录"}：{action.label}</p>
                <p className="mt-1 text-xs text-muted-foreground">
                  {action.operation === "end" ? "写入结束日期并将状态置为已结束，原记录继续保留。" : "仅用于录入错误；原因至少 4 个字，作废后不可撤销。"}
                </p>
              </div>
              {action.operation === "end" ? (
                <div className="w-40"><Label htmlFor="relationship-end-date">结束日期</Label><Input id="relationship-end-date" type="date" value={actionDate} onChange={(event) => setActionDate(event.target.value)} required /></div>
              ) : (
                <div className="w-80"><Label htmlFor="relationship-void-reason">作废原因</Label><Input id="relationship-void-reason" value={reason} onChange={(event) => setReason(event.target.value)} minLength={4} maxLength={200} placeholder="例如：班级选择错误" required autoFocus /></div>
              )}
              <Button type="submit" size="sm" disabled={submitting || (action.operation === "void" && reason.trim().length < 4)}>
                {submitting ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}确认
              </Button>
              <Button type="button" size="sm" variant="ghost" onClick={() => setAction(null)} disabled={submitting}>取消</Button>
            </form>
            {error ? <InlineError error={error} /> : null}
          </CardContent>
        </Card>
      ) : null}

      <div className="grid grid-cols-2 gap-5">
        <Card>
          <CardHeader className="pb-3"><div className="flex items-center justify-between"><div><CardTitle className="flex items-center gap-2 text-base"><BookOpenCheck className="h-4 w-4 text-primary" />任教记录</CardTitle><CardDescription className="mt-1">按教师、班级、学科与学期定位</CardDescription></div><Badge variant="outline">{visibleAssignments.length}</Badge></div></CardHeader>
          <CardContent className="space-y-3">
            {visibleAssignments.length === 0 ? <EmptyHistory text="当前没有任教记录" /> : visibleAssignments.map((item) => {
              const className = nameOfClass(classes, item.classId);
              const subjectName = subjects.find((subject) => subject.id === item.subjectId)?.name || item.subjectId;
              return (
                <div key={item.id} className="rounded-lg border p-4">
                  <div className="flex items-start justify-between gap-3">
                    <div><p className="text-sm font-medium">{className} · {subjectName}</p><p className="mt-1 text-xs text-muted-foreground">{kindLabels[item.assignmentKind]} · {semesterName(semesters, item.semesterId)}</p></div>
                    <StatusBadge status={item.status} voided={!!item.voidedAt} />
                  </div>
                  <p className="mt-3 flex items-center gap-1.5 text-xs text-muted-foreground"><CalendarDays className="h-3.5 w-3.5" />{item.startDate} 至 {item.endDate || "未定"}</p>
                  {item.note ? <p className="mt-2 text-xs leading-5">{item.note}</p> : null}
                  {item.voidReason ? <p className="mt-2 text-xs text-destructive">作废原因：{item.voidReason}</p> : null}
                  {!item.voidedAt ? <RecordActions onEnd={() => beginAction({ kind: "teaching", id: item.id, operation: "end", label: `${className} · ${subjectName}` }, item.startDate, item.semesterId)} onVoid={() => beginAction({ kind: "teaching", id: item.id, operation: "void", label: `${className} · ${subjectName}` }, item.startDate, item.semesterId)} ended={item.status === "ended"} /> : null}
                </div>
              );
            })}
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="pb-3"><div className="flex items-center justify-between"><div><CardTitle className="flex items-center gap-2 text-base"><UserCheck className="h-4 w-4 text-primary" />管理关系</CardTitle><CardDescription className="mt-1">同一班级同一学期仅一名在任班主任</CardDescription></div><Badge variant="outline">{visibleRoles.length}</Badge></div></CardHeader>
          <CardContent className="space-y-3">
            {visibleRoles.length === 0 ? <EmptyHistory text="当前没有班级管理记录" /> : visibleRoles.map((item) => {
              const className = nameOfClass(classes, item.classId);
              return (
                <div key={item.id} className="rounded-lg border p-4">
                  <div className="flex items-start justify-between gap-3">
                    <div><p className="text-sm font-medium">{className} · {roleLabels[item.role]}</p><p className="mt-1 text-xs text-muted-foreground">{item.isActing ? "临时代理 · " : ""}{semesterName(semesters, item.semesterId)}</p></div>
                    <StatusBadge status={item.status} voided={!!item.voidedAt} />
                  </div>
                  <p className="mt-3 flex items-center gap-1.5 text-xs text-muted-foreground"><CalendarDays className="h-3.5 w-3.5" />{item.startDate} 至 {item.endDate || "未定"}</p>
                  {item.voidReason ? <p className="mt-2 text-xs text-destructive">作废原因：{item.voidReason}</p> : null}
                  {!item.voidedAt ? <RecordActions onEnd={() => beginAction({ kind: "role", id: item.id, operation: "end", label: `${className} · ${roleLabels[item.role]}` }, item.startDate, item.semesterId)} onVoid={() => beginAction({ kind: "role", id: item.id, operation: "void", label: `${className} · ${roleLabels[item.role]}` }, item.startDate, item.semesterId)} ended={item.status === "ended"} /> : null}
                </div>
              );
            })}
          </CardContent>
        </Card>
      </div>
    </section>
  );
}

function TeachingForm({ teacher, classes, semesters, subjects, onSaved }: { teacher: Teacher; classes: ClassRoom[]; semesters: Semester[]; subjects: Subject[]; onSaved: () => Promise<void> }) {
  const activeClasses = classes.filter((item) => item.status === "active");
  const currentSemester = semesters.find((item) => item.isCurrent) || semesters[0];
  const [classId, setClassId] = useState("");
  const [subjectId, setSubjectId] = useState("sub_chem");
  const [semesterId, setSemesterId] = useState(currentSemester?.id || "");
  const [kind, setKind] = useState<TeachingAssignment["assignmentKind"]>("regular");
  const [startDate, setStartDate] = useState(defaultStart(currentSemester));
  const [endDate, setEndDate] = useState("");
  const [note, setNote] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const selectedClass = activeClasses.some((item) => item.id === classId) ? classId : activeClasses[0]?.id || "";
  const selectedSemester = semesters.some((item) => item.id === semesterId) ? semesterId : currentSemester?.id || "";
  const selectedSubject = subjects.some((item) => item.id === subjectId) ? subjectId : subjects.find((item) => item.id === "sub_chem")?.id || subjects[0]?.id || "";

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    try {
      await core.teachingAssignCreate({ teacherId: teacher.id, classId: selectedClass, subjectId: selectedSubject, semesterId: selectedSemester, assignmentKind: kind, startDate, endDate: endDate || undefined, note: note.trim() || undefined });
      setEndDate("");
      setNote("");
      await onSaved();
    } catch (cause) {
      setError(asCommandError(cause, "任教关系创建失败"));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <Card>
      <CardHeader className="pb-4"><CardTitle className="flex items-center gap-2 text-base"><Plus className="h-4 w-4 text-primary" />新增任教</CardTitle><CardDescription>临时代课必须设置结束日期</CardDescription></CardHeader>
      <CardContent>
        {error ? <InlineError error={error} /> : null}
        <form onSubmit={(event) => void submit(event)} className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <div><Label htmlFor="teaching-class">班级</Label><select id="teaching-class" value={selectedClass} onChange={(event) => setClassId(event.target.value)} className={selectClass} required>{activeClasses.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}</select></div>
            <div><Label htmlFor="teaching-subject">学科</Label><select id="teaching-subject" value={selectedSubject} onChange={(event) => setSubjectId(event.target.value)} className={selectClass} required>{subjects.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}</select></div>
            <div><Label htmlFor="teaching-semester">学期</Label><select id="teaching-semester" value={selectedSemester} onChange={(event) => setSemesterId(event.target.value)} className={selectClass} required>{semesters.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}</select></div>
            <div><Label htmlFor="teaching-kind">类型</Label><select id="teaching-kind" value={kind} onChange={(event) => setKind(event.target.value as TeachingAssignment["assignmentKind"])} className={selectClass}><option value="regular">常规任教</option><option value="temporary">临时代课</option><option value="long_term_substitute">长期代课</option></select></div>
            <div><Label htmlFor="teaching-start">开始日期</Label><Input id="teaching-start" type="date" value={startDate} onChange={(event) => setStartDate(event.target.value)} required /></div>
            <div><Label htmlFor="teaching-end">结束日期{kind === "temporary" ? " *" : ""}</Label><Input id="teaching-end" type="date" value={endDate} min={startDate} onChange={(event) => setEndDate(event.target.value)} required={kind === "temporary"} /></div>
          </div>
          <div><Label htmlFor="teaching-note">备注</Label><Input id="teaching-note" value={note} onChange={(event) => setNote(event.target.value)} maxLength={500} placeholder="可选，例如：接替原教师" /></div>
          <div className="flex justify-end"><Button type="submit" size="sm" disabled={submitting || !selectedClass || !selectedSemester || !selectedSubject || !startDate}>{submitting ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Plus className="h-4 w-4" />}保存任教关系</Button></div>
        </form>
      </CardContent>
    </Card>
  );
}

function RoleForm({ teacher, classes, semesters, onSaved }: { teacher: Teacher; classes: ClassRoom[]; semesters: Semester[]; onSaved: () => Promise<void> }) {
  const activeClasses = classes.filter((item) => item.status === "active");
  const currentSemester = semesters.find((item) => item.isCurrent) || semesters[0];
  const [classId, setClassId] = useState("");
  const [semesterId, setSemesterId] = useState(currentSemester?.id || "");
  const [role, setRole] = useState<"homeroom" | "assistant_homeroom">("homeroom");
  const [acting, setActing] = useState(false);
  const [startDate, setStartDate] = useState(defaultStart(currentSemester));
  const [endDate, setEndDate] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const selectedClass = activeClasses.some((item) => item.id === classId) ? classId : activeClasses[0]?.id || "";
  const selectedSemester = semesters.some((item) => item.id === semesterId) ? semesterId : currentSemester?.id || "";

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    try {
      await core.classRoleAssignCreate({ teacherId: teacher.id, classId: selectedClass, semesterId: selectedSemester, role, isActing: acting, startDate, endDate: endDate || undefined });
      setActing(false);
      setEndDate("");
      await onSaved();
    } catch (cause) {
      setError(asCommandError(cause, "管理关系创建失败"));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <Card>
      <CardHeader className="pb-4"><CardTitle className="flex items-center gap-2 text-base"><ShieldCheck className="h-4 w-4 text-primary" />设置管理角色</CardTitle><CardDescription>班主任与学科任教分开记录</CardDescription></CardHeader>
      <CardContent>
        {error ? <InlineError error={error} /> : null}
        <form onSubmit={(event) => void submit(event)} className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <div><Label htmlFor="role-class">班级</Label><select id="role-class" value={selectedClass} onChange={(event) => setClassId(event.target.value)} className={selectClass} required>{activeClasses.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}</select></div>
            <div><Label htmlFor="role-semester">学期</Label><select id="role-semester" value={selectedSemester} onChange={(event) => setSemesterId(event.target.value)} className={selectClass} required>{semesters.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}</select></div>
            <div><Label htmlFor="role-kind">角色</Label><select id="role-kind" value={role} onChange={(event) => setRole(event.target.value as "homeroom" | "assistant_homeroom")} className={selectClass}><option value="homeroom">班主任</option><option value="assistant_homeroom">副班主任</option></select></div>
            <label className="flex h-10 cursor-pointer items-center gap-2 self-end rounded-lg border px-3 text-sm"><input type="checkbox" checked={acting} onChange={(event) => setActing(event.target.checked)} className="h-4 w-4 accent-primary" />临时代理</label>
            <div><Label htmlFor="role-start">开始日期</Label><Input id="role-start" type="date" value={startDate} onChange={(event) => setStartDate(event.target.value)} required /></div>
            <div><Label htmlFor="role-end">结束日期{acting ? " *" : ""}</Label><Input id="role-end" type="date" value={endDate} min={startDate} onChange={(event) => setEndDate(event.target.value)} required={acting} /></div>
          </div>
          <div className="rounded-lg bg-muted/50 px-3 py-2.5 text-xs leading-5 text-muted-foreground">结束关系用于正常离任；录错时请作废并填写原因。两种操作都保留原始历史行。</div>
          <div className="flex justify-end"><Button type="submit" size="sm" disabled={submitting || !selectedClass || !selectedSemester || !startDate}>{submitting ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Plus className="h-4 w-4" />}保存管理关系</Button></div>
        </form>
      </CardContent>
    </Card>
  );
}

function RecordActions({ onEnd, onVoid, ended }: { onEnd: () => void; onVoid: () => void; ended: boolean }) {
  return <div className="mt-3 flex justify-end gap-1 border-t pt-2">{!ended ? <Button type="button" variant="ghost" size="sm" onClick={onEnd}>结束</Button> : null}<Button type="button" variant="ghost" size="sm" className="text-destructive" onClick={onVoid}>作废</Button></div>;
}

function StatusBadge({ status, voided }: { status: string; voided: boolean }) {
  if (voided) return <Badge variant="destructive">已作废</Badge>;
  return <Badge variant={status === "active" ? "success" : "secondary"}>{status === "active" ? "在任" : status === "planned" ? "计划" : "已结束"}</Badge>;
}

function EmptyHistory({ text }: { text: string }) {
  return <div className="rounded-lg border border-dashed px-4 py-8 text-center text-xs text-muted-foreground">{text}；可勾选上方选项查看历史。</div>;
}

function InlineError({ error }: { error: CoreCommandError }) {
  return <div role="alert" className="mt-3 rounded-lg border border-destructive/25 bg-destructive/5 px-3 py-2 text-xs text-destructive">{error.message} <span className="font-mono opacity-70">{error.code}</span></div>;
}

function nameOfClass(classes: ClassRoom[], id: string) {
  return classes.find((item) => item.id === id)?.name || id;
}

function semesterName(semesters: Semester[], id: string) {
  const semester = semesters.find((item) => item.id === id);
  return semester ? `${semester.name}（${semester.startDate.slice(0, 4)}）` : id;
}

function localToday() {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
}

function defaultStart(semester?: Semester) {
  if (!semester) return localToday();
  const today = localToday();
  return today >= semester.startDate && today <= semester.endDate ? today : semester.startDate;
}

function asCommandError(cause: unknown, fallback: string) {
  return cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", fallback);
}
