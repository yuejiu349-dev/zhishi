import { useCallback, useEffect, useMemo, useState } from "react";
import {
  CalendarDays,
  ChevronLeft,
  ChevronRight,
  LoaderCircle,
  Plus,
  Trash2,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { core, CoreCommandError } from "@/lib/commands";
import {
  WEEKDAY_LABELS,
  addDays,
  mondayOf,
  todayString,
  weekdayLabel,
} from "@/lib/dates";
import type {
  ClassRoom,
  ClassSession,
  Lesson,
  ScheduleOverride,
  ScheduleRule,
  Semester,
  Subject,
  TeachingAssignment,
} from "@/types/contracts";
import { LibraryPanel } from "./library-panel";
import { SessionWorkspace } from "./session-workspace";

const OVERRIDE_TYPES: { value: string; label: string; needsRule: boolean }[] = [
  { value: "reschedule", label: "调课", needsRule: true },
  { value: "substitute", label: "代课", needsRule: true },
  { value: "cancelled", label: "停课", needsRule: true },
  { value: "room_change", label: "换教室", needsRule: true },
  { value: "makeup", label: "补课", needsRule: false },
  { value: "exam", label: "考试占用", needsRule: false },
  { value: "activity", label: "活动占用", needsRule: false },
];

type SchedulePageProps = {
  focusSessionId: string | null;
  onFocusHandled: () => void;
};

export function SchedulePage({ focusSessionId, onFocusHandled }: SchedulePageProps) {
  const [tab, setTab] = useState<"timetable" | "library">("timetable");
  const [workspaceSessionId, setWorkspaceSessionId] = useState<string | null>(null);
  const [semesters, setSemesters] = useState<Semester[]>([]);
  const [semesterId, setSemesterId] = useState("");
  const [assignments, setAssignments] = useState<TeachingAssignment[]>([]);
  const [classes, setClasses] = useState<ClassRoom[]>([]);
  const [subjects, setSubjects] = useState<Subject[]>([]);
  const [lessons, setLessons] = useState<Lesson[]>([]);
  const [rules, setRules] = useState<ScheduleRule[]>([]);
  const [overrides, setOverrides] = useState<ScheduleOverride[]>([]);
  const [view, setView] = useState<"day" | "week">("week");
  const [anchorDate, setAnchorDate] = useState(todayString());
  const [sessions, setSessions] = useState<ClassSession[]>([]);
  const [ruleForm, setRuleForm] = useState({
    teachingAssignmentId: "",
    weekday: "1",
    periodNo: "1",
    startTime: "08:00",
    endTime: "08:45",
    room: "",
    defaultLessonId: "",
    note: "",
  });
  const [overrideForm, setOverrideForm] = useState({
    overrideType: "reschedule",
    ruleId: "",
    teachingAssignmentId: "",
    sessionDate: todayString(),
    newDate: "",
    substituteName: "",
    room: "",
    note: "",
  });
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");

  useEffect(() => {
    if (focusSessionId) {
      setWorkspaceSessionId(focusSessionId);
      onFocusHandled();
    }
  }, [focusSessionId, onFocusHandled]);

  const semester = useMemo(
    () => semesters.find((item) => item.id === semesterId) ?? null,
    [semesters, semesterId],
  );

  const refreshBase = useCallback(async () => {
    const [semesterRows, assignmentRows, classRows, subjectRows, lessonRows] = await Promise.all([
      core.semesterList(),
      core.teachingAssignList({}),
      core.classList(undefined, true),
      core.subjectList(),
      core.lessonList({}),
    ]);
    setSemesters(semesterRows);
    setAssignments(assignmentRows);
    setClasses(classRows);
    setSubjects(subjectRows);
    setLessons(lessonRows);
    setSemesterId((current) => {
      if (current) return current;
      const picked =
        semesterRows.find((item) => item.isCurrent) ?? semesterRows[semesterRows.length - 1];
      return picked?.id ?? "";
    });
  }, []);

  const refreshSchedule = useCallback(async () => {
    if (!semesterId) return;
    const [ruleRows, overrideRows] = await Promise.all([
      core.scheduleRuleList({ semesterId }),
      core.scheduleOverrideList({ semesterId }),
    ]);
    setRules(ruleRows);
    setOverrides(overrideRows);
  }, [semesterId]);

  const refreshSessions = useCallback(async () => {
    if (view === "day") {
      setSessions(await core.sessionListDay(anchorDate));
    } else {
      const monday = mondayOf(anchorDate);
      setSessions(await core.sessionListRange(monday, addDays(monday, 6)));
    }
  }, [view, anchorDate]);

  useEffect(() => {
    refreshBase().catch((cause) => setError(errorText(cause, "读取课程表基础数据失败")));
  }, [refreshBase]);

  useEffect(() => {
    refreshSchedule().catch((cause) => setError(errorText(cause, "读取课表规则失败")));
  }, [refreshSchedule]);

  useEffect(() => {
    refreshSessions().catch((cause) => setError(errorText(cause, "读取课程安排失败")));
  }, [refreshSessions]);

  async function run(key: string, action: () => Promise<void>, fallback: string, okText?: string) {
    setBusy(key);
    setError("");
    setMessage("");
    try {
      await action();
      await Promise.all([refreshSchedule(), refreshSessions()]);
      if (okText) setMessage(okText);
    } catch (cause) {
      setError(errorText(cause, fallback));
    } finally {
      setBusy(null);
    }
  }

  const assignmentLabel = useCallback(
    (assignment: TeachingAssignment) => {
      const className = classes.find((item) => item.id === assignment.classId)?.name ?? assignment.classId;
      const subjectName = subjects.find((item) => item.id === assignment.subjectId)?.name ?? assignment.subjectId;
      return `${className} · ${subjectName}`;
    },
    [classes, subjects],
  );

  const semesterAssignments = useMemo(
    () => assignments.filter((item) => !semesterId || item.semesterId === semesterId),
    [assignments, semesterId],
  );

  if (workspaceSessionId) {
    return (
      <SessionWorkspace
        sessionId={workspaceSessionId}
        onBack={() => {
          setWorkspaceSessionId(null);
          void refreshSessions().catch(() => undefined);
        }}
      />
    );
  }

  const weekDays = Array.from({ length: 7 }, (_, i) => addDays(mondayOf(anchorDate), i));
  const overrideType = OVERRIDE_TYPES.find((item) => item.value === overrideForm.overrideType);

  return (
    <div className="animate-enter mx-auto max-w-[1240px] px-7 py-8">
      <section className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <Badge variant="secondary" className="mb-3">课程表</Badge>
          <h1 className="text-[28px] font-semibold tracking-tight">课程表与课程工作区</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            周课表规则按学期维护，特殊日期用调整处理；点任意一节课进入课程工作区做课前、课中、课后记录。
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Label htmlFor="sch-semester" className="text-sm text-muted-foreground">学期</Label>
          <select
            id="sch-semester"
            value={semesterId}
            onChange={(event) => setSemesterId(event.target.value)}
            className="h-10 rounded-lg border border-input bg-background px-3 text-sm"
          >
            {semesters.length === 0 ? <option value="">暂无学期</option> : null}
            {semesters.map((item) => (
              <option key={item.id} value={item.id}>
                {item.name}（{item.startDate} ~ {item.endDate}）
              </option>
            ))}
          </select>
        </div>
      </section>

      <div className="mt-5 flex gap-2">
        <Button variant={tab === "timetable" ? "default" : "outline"} onClick={() => setTab("timetable")}>
          <CalendarDays className="h-4 w-4" /> 课程表
        </Button>
        <Button variant={tab === "library" ? "default" : "outline"} onClick={() => setTab("library")}>
          教材教案库
        </Button>
      </div>

      {error ? (
        <div className="mt-5 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive">{error}</div>
      ) : null}
      {message ? (
        <div className="mt-5 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-700">{message}</div>
      ) : null}

      {tab === "library" ? (
        <div className="mt-6">
          <LibraryPanel />
        </div>
      ) : (
        <>
          <Card className="mt-6">
            <CardHeader className="pb-3">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <CardTitle className="flex items-center gap-2">
                  <CalendarDays className="h-4 w-4" />
                  {view === "day"
                    ? `${anchorDate}（${weekdayLabel(anchorDate)}）`
                    : `${weekDays[0]} ~ ${weekDays[6]}`}
                </CardTitle>
                <div className="flex items-center gap-1.5">
                  <Button size="sm" variant={view === "day" ? "default" : "outline"} onClick={() => setView("day")}>今日视图</Button>
                  <Button size="sm" variant={view === "week" ? "default" : "outline"} onClick={() => setView("week")}>本周视图</Button>
                  <Button size="sm" variant="ghost" onClick={() => setAnchorDate(addDays(anchorDate, view === "day" ? -1 : -7))} aria-label="上一段">
                    <ChevronLeft className="h-4 w-4" />
                  </Button>
                  <Button size="sm" variant="outline" onClick={() => setAnchorDate(todayString())}>回到今天</Button>
                  <Button size="sm" variant="ghost" onClick={() => setAnchorDate(addDays(anchorDate, view === "day" ? 1 : 7))} aria-label="下一段">
                    <ChevronRight className="h-4 w-4" />
                  </Button>
                </div>
              </div>
              <CardDescription>
                {semester ? `当前学期：${semester.name}` : "尚未选择学期"}；课程由规则与调整实时生成，点一节课进入工作区
              </CardDescription>
            </CardHeader>
            <CardContent>
              {view === "day" ? (
                <div className="space-y-2">
                  {sessions.length === 0 ? (
                    <p className="text-sm text-muted-foreground">这一天没有课程。</p>
                  ) : (
                    sessions.map((session) => (
                      <SessionRow key={session.id} session={session} onOpen={() => setWorkspaceSessionId(session.id)} />
                    ))
                  )}
                </div>
              ) : (
                <div className="grid grid-cols-7 gap-2">
                  {weekDays.map((day, index) => (
                    <div key={day} className="min-h-[120px] rounded-lg border border-border p-2">
                      <div className={`mb-2 text-xs font-medium ${day === todayString() ? "text-primary" : "text-muted-foreground"}`}>
                        {WEEKDAY_LABELS[index]} {day.slice(5)}
                      </div>
                      <div className="space-y-1.5">
                        {sessions
                          .filter((session) => session.sessionDate === day)
                          .map((session) => (
                            <button
                              key={session.id}
                              type="button"
                              onClick={() => setWorkspaceSessionId(session.id)}
                              className={`block w-full rounded-md px-2 py-1.5 text-left text-xs leading-4 transition-colors ${
                                session.status === "cancelled"
                                  ? "bg-destructive/10 text-muted-foreground line-through"
                                  : session.status === "done"
                                    ? "bg-secondary text-muted-foreground"
                                    : "bg-primary/10 hover:bg-primary/20"
                              }`}
                            >
                              {session.startTime ?? ""} {session.className} {session.subjectName ?? ""}
                              {session.sessionKind !== "regular" ? `（${session.sessionKind === "makeup" ? "补" : session.sessionKind === "exam" ? "考" : "活动"}）` : ""}
                            </button>
                          ))}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </CardContent>
          </Card>

          <div className="mt-6 grid grid-cols-[minmax(340px,1fr)_minmax(340px,1fr)] gap-5">
            <Card>
              <CardHeader>
                <CardTitle>周课表规则</CardTitle>
                <CardDescription>每周固定课程；同一任课安排在同一星期、同一节次只能有一条</CardDescription>
              </CardHeader>
              <CardContent className="space-y-3">
                <div className="space-y-2">
                  {rules.length === 0 ? (
                    <p className="text-sm text-muted-foreground">本学期还没有课表规则。</p>
                  ) : (
                    rules.map((rule) => (
                      <div key={rule.id} className="flex items-center justify-between rounded-lg border border-border px-3 py-2">
                        <div className="text-sm">
                          <span className="font-medium">
                            {WEEKDAY_LABELS[rule.weekday - 1]} 第{rule.periodNo}节
                          </span>
                          <span className="ml-2 text-muted-foreground">
                            {rule.startTime}–{rule.endTime} · {rule.className} {rule.subjectName}
                            {rule.room ? ` · ${rule.room}` : ""}
                          </span>
                        </div>
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={busy !== null}
                          onClick={() => void run(`rule-del-${rule.id}`, async () => {
                            await core.scheduleRuleDelete(rule.id);
                          }, "删除规则失败", "规则已删除（未被记录过的已生成课程会一并移除）")}
                          aria-label="删除规则"
                        >
                          <Trash2 className="h-4 w-4" />
                        </Button>
                      </div>
                    ))
                  )}
                </div>
                <div className="space-y-2 border-t pt-3">
                  <Label>新增规则</Label>
                  <select
                    value={ruleForm.teachingAssignmentId}
                    onChange={(event) => setRuleForm((cur) => ({ ...cur, teachingAssignmentId: event.target.value }))}
                    className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                    aria-label="任课安排"
                  >
                    <option value="">— 选择任课安排（班级 · 学科）—</option>
                    {semesterAssignments.map((assignment) => (
                      <option key={assignment.id} value={assignment.id}>{assignmentLabel(assignment)}</option>
                    ))}
                  </select>
                  <div className="grid grid-cols-4 gap-2">
                    <select
                      value={ruleForm.weekday}
                      onChange={(event) => setRuleForm((cur) => ({ ...cur, weekday: event.target.value }))}
                      className="h-10 rounded-lg border border-input bg-background px-2 text-sm"
                      aria-label="星期"
                    >
                      {WEEKDAY_LABELS.map((label, index) => (
                        <option key={label} value={index + 1}>{label}</option>
                      ))}
                    </select>
                    <Input
                      type="number"
                      min={1}
                      value={ruleForm.periodNo}
                      onChange={(event) => setRuleForm((cur) => ({ ...cur, periodNo: event.target.value }))}
                      aria-label="节次"
                    />
                    <Input
                      type="time"
                      value={ruleForm.startTime}
                      onChange={(event) => setRuleForm((cur) => ({ ...cur, startTime: event.target.value }))}
                      aria-label="开始时间"
                    />
                    <Input
                      type="time"
                      value={ruleForm.endTime}
                      onChange={(event) => setRuleForm((cur) => ({ ...cur, endTime: event.target.value }))}
                      aria-label="结束时间"
                    />
                  </div>
                  <div className="grid grid-cols-2 gap-2">
                    <Input
                      value={ruleForm.room}
                      onChange={(event) => setRuleForm((cur) => ({ ...cur, room: event.target.value }))}
                      placeholder="教室（可选）"
                    />
                    <select
                      value={ruleForm.defaultLessonId}
                      onChange={(event) => setRuleForm((cur) => ({ ...cur, defaultLessonId: event.target.value }))}
                      className="h-10 rounded-lg border border-input bg-background px-2 text-sm"
                      aria-label="默认教案"
                    >
                      <option value="">默认教案（可选）</option>
                      {lessons.map((lesson) => (
                        <option key={lesson.id} value={lesson.id}>{lesson.title}</option>
                      ))}
                    </select>
                  </div>
                  <Button
                    disabled={busy !== null || !semesterId || !ruleForm.teachingAssignmentId}
                    onClick={() => void run("rule-add", async () => {
                      await core.scheduleRuleUpsert({
                        teachingAssignmentId: ruleForm.teachingAssignmentId,
                        semesterId,
                        weekday: Number(ruleForm.weekday),
                        periodNo: Number(ruleForm.periodNo),
                        startTime: ruleForm.startTime,
                        endTime: ruleForm.endTime,
                        room: ruleForm.room.trim() || undefined,
                        defaultLessonId: ruleForm.defaultLessonId || undefined,
                        note: ruleForm.note.trim() || undefined,
                      });
                    }, "保存规则失败", "课表规则已保存，课程已按新规则生成")}
                  >
                    {busy === "rule-add" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Plus className="h-4 w-4" />}
                    添加规则
                  </Button>
                  {semesterAssignments.length === 0 ? (
                    <p className="text-xs text-muted-foreground">本学期还没有任课安排，请先到「教师与班级」页创建任课安排。</p>
                  ) : null}
                </div>
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>特殊日期调整</CardTitle>
                <CardDescription>调课、代课、停课、换教室作用于某一条规则的某一天；补课、考试、活动是独立新增</CardDescription>
              </CardHeader>
              <CardContent className="space-y-3">
                <div className="space-y-2">
                  {overrides.length === 0 ? (
                    <p className="text-sm text-muted-foreground">本学期暂无调整记录。</p>
                  ) : (
                    overrides.map((item) => (
                      <div key={item.id} className="flex items-center justify-between rounded-lg border border-border px-3 py-2">
                        <div className="text-sm">
                          <span className="font-medium">
                            {item.sessionDate} · {OVERRIDE_TYPES.find((t) => t.value === item.overrideType)?.label ?? item.overrideType}
                          </span>
                          <span className="ml-2 text-muted-foreground">
                            {item.className ?? ""} {item.newDate ? `→ ${item.newDate}` : ""}
                            {item.substituteName ? ` · 代课：${item.substituteName}` : ""}
                            {item.room ? ` · ${item.room}` : ""}
                          </span>
                        </div>
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={busy !== null}
                          onClick={() => void run(`ov-del-${item.id}`, async () => {
                            await core.scheduleOverrideDelete(item.id);
                          }, "撤销调整失败", "调整已撤销")}
                          aria-label="撤销调整"
                        >
                          <Trash2 className="h-4 w-4" />
                        </Button>
                      </div>
                    ))
                  )}
                </div>
                <div className="space-y-2 border-t pt-3">
                  <Label>新增调整</Label>
                  <div className="grid grid-cols-2 gap-2">
                    <select
                      value={overrideForm.overrideType}
                      onChange={(event) => setOverrideForm((cur) => ({ ...cur, overrideType: event.target.value }))}
                      className="h-10 rounded-lg border border-input bg-background px-2 text-sm"
                      aria-label="调整类型"
                    >
                      {OVERRIDE_TYPES.map((type) => (
                        <option key={type.value} value={type.value}>{type.label}</option>
                      ))}
                    </select>
                    <Input
                      type="date"
                      value={overrideForm.sessionDate}
                      onChange={(event) => setOverrideForm((cur) => ({ ...cur, sessionDate: event.target.value }))}
                      aria-label="原上课日期"
                    />
                  </div>
                  {overrideType?.needsRule ? (
                    <select
                      value={overrideForm.ruleId}
                      onChange={(event) => setOverrideForm((cur) => ({ ...cur, ruleId: event.target.value }))}
                      className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                      aria-label="作用的课表规则"
                    >
                      <option value="">— 选择要调整的课表规则 —</option>
                      {rules.map((rule) => (
                        <option key={rule.id} value={rule.id}>
                          {WEEKDAY_LABELS[rule.weekday - 1]} 第{rule.periodNo}节 · {rule.className} {rule.subjectName}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <select
                      value={overrideForm.teachingAssignmentId}
                      onChange={(event) => setOverrideForm((cur) => ({ ...cur, teachingAssignmentId: event.target.value }))}
                      className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                      aria-label="任课安排"
                    >
                      <option value="">— 选择任课安排（班级 · 学科）—</option>
                      {semesterAssignments.map((assignment) => (
                        <option key={assignment.id} value={assignment.id}>{assignmentLabel(assignment)}</option>
                      ))}
                    </select>
                  )}
                  {overrideForm.overrideType === "reschedule" || overrideForm.overrideType === "makeup" ? (
                    <Input
                      type="date"
                      value={overrideForm.newDate}
                      onChange={(event) => setOverrideForm((cur) => ({ ...cur, newDate: event.target.value }))}
                      aria-label="新上课日期"
                    />
                  ) : null}
                  {overrideForm.overrideType === "substitute" ? (
                    <Input
                      value={overrideForm.substituteName}
                      onChange={(event) => setOverrideForm((cur) => ({ ...cur, substituteName: event.target.value }))}
                      placeholder="代课教师姓名"
                    />
                  ) : null}
                  {overrideForm.overrideType === "room_change" || overrideForm.overrideType === "makeup" ? (
                    <Input
                      value={overrideForm.room}
                      onChange={(event) => setOverrideForm((cur) => ({ ...cur, room: event.target.value }))}
                      placeholder="教室"
                    />
                  ) : null}
                  <Input
                    value={overrideForm.note}
                    onChange={(event) => setOverrideForm((cur) => ({ ...cur, note: event.target.value }))}
                    placeholder="备注（可选）"
                  />
                  <Button
                    disabled={
                      busy !== null ||
                      !semesterId ||
                      (overrideType?.needsRule ? !overrideForm.ruleId : !overrideForm.teachingAssignmentId)
                    }
                    onClick={() => void run("ov-add", async () => {
                      await core.scheduleOverrideCreate({
                        ruleId: overrideType?.needsRule ? overrideForm.ruleId : undefined,
                        teachingAssignmentId: overrideType?.needsRule ? undefined : overrideForm.teachingAssignmentId,
                        semesterId,
                        sessionDate: overrideForm.sessionDate,
                        overrideType: overrideForm.overrideType as ScheduleOverride["overrideType"],
                        newDate: overrideForm.newDate || undefined,
                        substituteName: overrideForm.substituteName.trim() || undefined,
                        room: overrideForm.room.trim() || undefined,
                        note: overrideForm.note.trim() || undefined,
                      });
                    }, "保存调整失败", "调整已保存，课程安排已更新")}
                  >
                    {busy === "ov-add" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Plus className="h-4 w-4" />}
                    添加调整
                  </Button>
                </div>
              </CardContent>
            </Card>
          </div>
        </>
      )}
    </div>
  );
}

function SessionRow({ session, onOpen }: { session: ClassSession; onOpen: () => void }) {
  return (
    <button
      type="button"
      onClick={onOpen}
      className="flex w-full items-center justify-between rounded-lg border border-border px-3 py-2.5 text-left transition-colors hover:bg-secondary/60"
    >
      <div className="min-w-0">
        <div className="truncate text-sm font-medium">
          {session.startTime ?? "--:--"} · {session.className} {session.subjectName ?? ""}
          {session.lessonTitle ? ` · 《${session.lessonTitle}》` : ""}
        </div>
        <div className="mt-0.5 text-xs text-muted-foreground">
          {session.chapterTitle ?? "未定章节"}
          {session.room ? ` · ${session.room}` : ""}
          {session.substituteName ? ` · 代课：${session.substituteName}` : ""}
        </div>
      </div>
      <Badge variant={session.status === "done" ? "secondary" : session.status === "cancelled" ? "destructive" : "outline"}>
        {session.status === "done" ? "已上完" : session.status === "cancelled" ? "已停课" : "待上课"}
      </Badge>
    </button>
  );
}

function errorText(cause: unknown, fallback: string): string {
  return cause instanceof CoreCommandError ? `[${cause.code}] ${cause.message}` : fallback;
}
