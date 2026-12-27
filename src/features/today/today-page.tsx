import { useCallback, useEffect, useState, type FormEvent } from "react";
import { CalendarDays, CheckCircle2, Circle, ClipboardList, LoaderCircle, NotebookPen, Pencil, Sparkles } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Notice, asErrorText } from "@/components/ui/modal";
import { core } from "@/lib/commands";
import { formatYmd, formatTime, todayYmd, WEEKDAY_LABELS, weekIndexOf } from "@/lib/dates";
import { useCoreData } from "@/lib/use-core-data";
import type {
  AdminTask,
  AdminTaskUpsertInput,
  QuickNote,
  QuickNoteCategory,
  ScheduleOccurrence,
  TodayOverview,
} from "@/types/contracts";

const NOTE_CATEGORIES: { value: QuickNoteCategory; label: string }[] = [
  { value: "inbox", label: "先记下来（收件箱）" },
  { value: "class_observation", label: "课堂观察" },
  { value: "student_note", label: "学生情况" },
  { value: "idea", label: "教学灵感" },
  { value: "todo", label: "待办" },
  { value: "teaching", label: "教学内容" },
];

const STATUS_LABEL: Record<ScheduleOccurrence["status"], string> = {
  scheduled: "待上",
  cancelled: "已停课",
  done: "已完成",
};

type TaskDraft = {
  id: string | null;
  title: string;
  typeId: string;
  dueAt: string;
  description: string;
  sourceRef: string;
};

const EMPTY_TASK: TaskDraft = { id: null, title: "", typeId: "", dueAt: "", description: "", sourceRef: "" };

type TodayPageProps = { onOpenLesson: (occurrenceId: string) => void };

export function TodayPage({ onOpenLesson }: TodayPageProps) {
  const base = useCoreData();
  const today = todayYmd();
  const [overview, setOverview] = useState<TodayOverview | null>(null);
  const [courses, setCourses] = useState<ScheduleOccurrence[]>([]);
  const [tasks, setTasks] = useState<AdminTask[]>([]);
  const [notes, setNotes] = useState<QuickNote[]>([]);
  const [reminders, setReminders] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [noteText, setNoteText] = useState("");
  const [noteCategory, setNoteCategory] = useState<QuickNoteCategory>("inbox");
  const [taskDraft, setTaskDraft] = useState<TaskDraft>(EMPTY_TASK);

  const load = useCallback(async () => {
    const [nextOverview, nextCourses, openTasks, nextNotes] = await Promise.all([
      core.todayOverview(),
      core.scheduleList({ fromDate: today, toDate: today }),
      core.adminTaskList({ includeArchived: false }),
      core.quickNoteList({ limit: 8 }),
    ]);
    setOverview(nextOverview);
    setCourses(nextCourses);
    setTasks(openTasks.filter((item) => item.status !== "done" && item.status !== "cancelled"));
    setNotes(nextNotes);

    // 每节课"上次留下的东西"：上一次课后整理里写下的遗留事项。
    const previous = await Promise.all(
      nextCourses.map(async (course) => {
        try {
          const last = await core.workflowPrevious(course.id);
          const text = last ? summarizeWorkflow(last.content) : "";
          return [course.id, text] as const;
        } catch {
          return [course.id, ""] as const;
        }
      }),
    );
    setReminders(Object.fromEntries(previous));
  }, [today]);

  useEffect(() => {
    void load().catch((cause) => setError(asErrorText(cause, "首页数据读取失败")));
  }, [load]);

  const semester = base.currentSemester;
  const weekNo = semester ? weekIndexOf(today, semester.startDate) : null;
  const taughtSubjects = Array.from(new Map(
    base.teachingAssignments
      .filter((item) => item.semesterId === semester?.id && item.status !== "ended")
      .map((item) => [item.subjectId, base.subjectName(item.subjectId)]),
  ).entries());
  const taughtClassIds = Array.from(new Set(
    base.teachingAssignments.filter((item) => item.semesterId === semester?.id && item.status !== "ended").map((item) => item.classId),
  ));

  /** 今日待办：今天到期、已逾期、没写日期的，以及关联了今天课程的。 */
  const todayCourseIds = new Set(courses.map((item) => item.id));
  const todaysTasks = tasks
    .filter((item) => !item.dueAt || item.dueAt.slice(0, 10) <= today || (item.sourceRef && todayCourseIds.has(item.sourceRef)))
    .sort((a, b) => (a.dueAt ?? "9999").localeCompare(b.dueAt ?? "9999"));
  const overdue = tasks.filter((item) => item.dueAt && item.dueAt.slice(0, 10) < today).length;
  const inboxCount = notes.filter((item) => item.category === "inbox").length;

  async function run(key: string, action: () => Promise<void>, done?: string) {
    setBusy(key);
    setError(null);
    setMessage(null);
    try {
      await action();
      if (done) setMessage(done);
      await load();
    } catch (cause) {
      setError(asErrorText(cause, "操作失败"));
    } finally {
      setBusy(null);
    }
  }

  function saveNote(event: FormEvent) {
    event.preventDefault();
    const content = noteText.trim();
    if (!content) return;
    void run("note", async () => {
      await core.quickNoteSave({ content, category: noteCategory });
      setNoteText("");
    }, "已记录");
  }

  function categorize(note: QuickNote, category: QuickNoteCategory) {
    void run(`note-${note.id}`, async () => {
      await core.quickNoteCategorize(note.id, category);
    }, "已归类");
  }

  function submitTask(event: FormEvent) {
    event.preventDefault();
    const title = taskDraft.title.trim();
    if (!title || !taskDraft.typeId) {
      setError("待办需要标题和类型");
      return;
    }
    const request: AdminTaskUpsertInput = {
      id: taskDraft.id ?? undefined,
      typeId: taskDraft.typeId,
      title,
      dueAt: taskDraft.dueAt || undefined,
      description: taskDraft.description.trim() || undefined,
      sourceRef: taskDraft.sourceRef || undefined,
    };
    void run("task", async () => {
      await core.adminTaskUpsert(request);
      setTaskDraft(EMPTY_TASK);
    }, "待办已保存");
  }

  function toggleTask(task: AdminTask) {
    void run(`task-${task.id}`, async () => {
      await core.adminTaskUpsert({
        id: task.id,
        typeId: task.typeId,
        title: task.title,
        status: task.status === "done" ? "todo" : "done",
      });
    }, task.status === "done" ? "已恢复为未完成" : "已完成");
  }

  const draftTypeId = taskDraft.typeId || base.taskTypes[0]?.id || "";

  return (
    <div className="animate-enter mx-auto max-w-[1320px] px-7 py-8">
      <section className="flex flex-wrap items-end justify-between gap-6">
        <div>
          <h1 className="text-[28px] font-semibold tracking-tight">{formatYmd(today)}</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            {base.teacher ? (
              <>
                {base.teacher.name}
                {base.teacher.title ? ` · ${base.teacher.title}` : ""}
                {semester ? ` · ${semester.name}${weekNo ? `（第 ${weekNo} 周）` : ""}` : " · 尚未设置当前学期"}
                {taughtSubjects.length ? ` · 任教 ${taughtSubjects.map(([, name]) => name).join("、")}` : ""}
                {taughtClassIds.length ? ` · ${taughtClassIds.length} 个班` : ""}
              </>
            ) : (
              "尚未建立教师身份，请先到「教师与班级」完成建档"
            )}
          </p>
        </div>
        <Button type="button" variant="outline" onClick={() => void load().catch((cause) => setError(asErrorText(cause, "刷新失败")))}>
          刷新
        </Button>
      </section>

      <Notice error={error} message={message} />

      <section className="mt-6 grid grid-cols-2 gap-4 md:grid-cols-4">
        <Stat label="今日课程" value={overview?.courseCount ?? courses.length} />
        <Stat label="今日待办" value={overview?.todoToday ?? todaysTasks.length} />
        <Stat label="已逾期任务" value={overview?.overdueTasks ?? overdue} tone={overdue > 0 ? "warn" : "normal"} />
        <Stat label="收件箱未归类" value={inboxCount} tone={inboxCount > 0 ? "warn" : "normal"} />
      </section>

      <div className="mt-6 grid grid-cols-1 gap-5 xl:grid-cols-[minmax(0,1.5fr)_minmax(0,1fr)]">
        <div className="space-y-5">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <CalendarDays className="h-4 w-4" /> 今日课程
              </CardTitle>
            </CardHeader>
            <CardContent className="space-y-2">
              {courses.length === 0 ? (
                <p className="text-sm text-muted-foreground">今天没有排课。</p>
              ) : (
                courses.map((course) => (
                  <div key={course.id} className="rounded-lg border border-border px-4 py-3">
                    <div className="flex flex-wrap items-center gap-2">
                      <Badge variant="secondary">第 {course.slot} 节</Badge>
                      <span className="text-sm text-muted-foreground">
                        {course.startTime ?? ""}{course.startTime && course.endTime ? `–${course.endTime}` : ""}
                      </span>
                      <span className="text-sm font-medium">{course.subjectName ?? "未填学科"}</span>
                      <span className="text-sm text-muted-foreground">{course.className ?? "不指定班级"}</span>
                      {course.room ? <span className="text-xs text-muted-foreground">{course.room}</span> : null}
                      <Badge variant={course.status === "done" ? "outline" : course.status === "cancelled" ? "destructive" : "default"}>
                        {STATUS_LABEL[course.status]}
                      </Badge>
                      <Button type="button" size="sm" variant="outline" className="ml-auto" onClick={() => onOpenLesson(course.id)} disabled={course.status === "cancelled"}>
                        进入备课
                      </Button>
                    </div>
                    <div className="mt-1.5 text-xs text-muted-foreground">
                      教案：{course.lessonTitle ?? "未关联教案"}
                      {course.notes ? ` · 备注：${course.notes}` : ""}
                    </div>
                    {reminders[course.id] ? (
                      <div className="mt-2 rounded-md bg-amber-500/10 px-3 py-2 text-xs leading-5 text-amber-800">
                        上次课后留下：{reminders[course.id]}
                      </div>
                    ) : null}
                  </div>
                ))
              )}
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <NotebookPen className="h-4 w-4" /> 随手记录
              </CardTitle>
            </CardHeader>
            <CardContent>
              <form onSubmit={saveNote} className="flex flex-col gap-2 md:flex-row">
                <Input
                  value={noteText}
                  onChange={(event) => setNoteText(event.target.value)}
                  placeholder="课堂上想到的、路上看到的教学点子，先记下来"
                  maxLength={2000}
                  className="min-w-0 flex-1"
                />
                <select
                  value={noteCategory}
                  onChange={(event) => setNoteCategory(event.target.value as QuickNoteCategory)}
                  className="h-10 rounded-lg border border-input bg-background px-3 text-sm"
                  aria-label="记录分类"
                >
                  {NOTE_CATEGORIES.map((item) => (
                    <option key={item.value} value={item.value}>{item.label}</option>
                  ))}
                </select>
                <Button type="submit" disabled={busy !== null || !noteText.trim()}>
                  {busy === "note" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                  记下
                </Button>
              </form>
              <div className="mt-4 space-y-1.5">
                {notes.length === 0 ? <p className="text-sm text-muted-foreground">还没有记录。</p> : null}
                {notes.map((note) => (
                  <div key={note.id} className="flex flex-wrap items-center gap-2 rounded-md border border-border/70 px-3 py-2">
                    <span className="min-w-0 flex-1 text-sm">{note.content}</span>
                    <span className="text-xs text-muted-foreground">{formatTime(note.occurredAt)}</span>
                    <select
                      value={note.category}
                      onChange={(event) => categorize(note, event.target.value as QuickNoteCategory)}
                      className="h-8 rounded-md border border-input bg-background px-2 text-xs"
                      aria-label="归类这条记录"
                      disabled={busy !== null}
                    >
                      {NOTE_CATEGORIES.map((item) => (
                        <option key={item.value} value={item.value}>{item.label}</option>
                      ))}
                    </select>
                  </div>
                ))}
              </div>
            </CardContent>
          </Card>
        </div>

        <div className="space-y-5">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <ClipboardList className="h-4 w-4" /> 今日待办
              </CardTitle>
            </CardHeader>
            <CardContent>
              <form onSubmit={submitTask} className="space-y-2 rounded-lg border border-border p-3">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-medium text-muted-foreground">{taskDraft.id ? "编辑待办" : "添加待办"}</span>
                  {taskDraft.id ? (
                    <Button type="button" size="sm" variant="ghost" onClick={() => setTaskDraft(EMPTY_TASK)}>取消编辑</Button>
                  ) : null}
                </div>
                <Input
                  value={taskDraft.title}
                  onChange={(event) => setTaskDraft({ ...taskDraft, title: event.target.value })}
                  placeholder="要做什么"
                  maxLength={200}
                />
                <div className="grid grid-cols-2 gap-2">
                  <select
                    value={draftTypeId}
                    onChange={(event) => setTaskDraft({ ...taskDraft, typeId: event.target.value })}
                    className="h-10 rounded-lg border border-input bg-background px-3 text-sm"
                    aria-label="待办类型"
                  >
                    {base.taskTypes.map((item) => (
                      <option key={item.id} value={item.id}>{item.name}</option>
                    ))}
                  </select>
                  <Input
                    type="date"
                    value={taskDraft.dueAt || today}
                    onChange={(event) => setTaskDraft({ ...taskDraft, dueAt: event.target.value })}
                    aria-label="截止日期"
                  />
                </div>
                <select
                  value={taskDraft.sourceRef}
                  onChange={(event) => setTaskDraft({ ...taskDraft, sourceRef: event.target.value })}
                  className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                  aria-label="关联课程"
                >
                  <option value="">不关联课程（个人事务 / 行政 / 教研）</option>
                  {courses.map((course) => (
                    <option key={course.id} value={course.id}>
                      第 {course.slot} 节 {course.subjectName ?? ""} {course.className ?? ""}
                    </option>
                  ))}
                </select>
                <Input
                  value={taskDraft.description}
                  onChange={(event) => setTaskDraft({ ...taskDraft, description: event.target.value })}
                  placeholder="说明（可选）"
                />
                <Button type="submit" disabled={busy !== null || !taskDraft.title.trim()}>
                  {busy === "task" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                  {taskDraft.id ? "保存修改" : "添加"}
                </Button>
              </form>

              <div className="mt-3 space-y-1.5">
                {todaysTasks.length === 0 ? <p className="text-sm text-muted-foreground">今天没有待办。</p> : null}
                {todaysTasks.map((task) => (
                  <div key={task.id} className="flex items-start gap-2 rounded-md border border-border/70 px-3 py-2">
                    <button
                      type="button"
                      onClick={() => toggleTask(task)}
                      disabled={busy !== null}
                      aria-label={task.status === "done" ? "标记为未完成" : "标记为完成"}
                      className="mt-0.5 shrink-0"
                    >
                      {task.status === "done" ? <CheckCircle2 className="h-4 w-4 text-emerald-600" /> : <Circle className="h-4 w-4 text-muted-foreground" />}
                    </button>
                    <div className="min-w-0 flex-1">
                      <div className="text-sm">{task.title}</div>
                      <div className="text-xs text-muted-foreground">
                        {task.typeName}
                        {task.dueAt ? ` · ${task.dueAt.slice(0, 10)}` : " · 无截止日期"}
                        {task.dueAt && task.dueAt.slice(0, 10) < today ? <span className="text-destructive"> · 已逾期</span> : null}
                      </div>
                    </div>
                    <Button type="button" size="sm" variant="ghost" onClick={() => setTaskDraft({
                      id: task.id,
                      title: task.title,
                      typeId: task.typeId,
                      dueAt: task.dueAt ?? "",
                      description: task.description ?? "",
                      sourceRef: task.sourceRef ?? "",
                    })} aria-label="编辑这条待办">
                      <Pencil className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                ))}
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <Sparkles className="h-4 w-4" /> 下一步与提醒
              </CardTitle>
            </CardHeader>
            <CardContent>
              <ul className="space-y-2 text-sm leading-6">
                <li>今天 {WEEKDAY_LABELS[(overview?.weekday ?? 1) - 1]}，共 {courses.length} 节课，其中 {courses.filter((item) => !item.lessonId && item.status === "scheduled").length} 节还没关联教案。</li>
                {overdue > 0 ? <li className="text-destructive">有 {overdue} 项任务已过截止日期，见右侧待办。</li> : <li>没有逾期的任务。</li>}
                {inboxCount > 0 ? <li>收件箱里有 {inboxCount} 条记录还没归类。</li> : <li>收件箱是空的。</li>}
                {courses.some((item) => reminders[item.id]) ? (
                  <li>有课程带着上次课后的遗留事项，已标在对应课程下方，备课时记得处理。</li>
                ) : null}
              </ul>
            </CardContent>
          </Card>
        </div>
      </div>
    </div>
  );
}

function Stat({ label, value, tone = "normal" }: { label: string; value: number; tone?: "normal" | "warn" }) {
  return (
    <div className="rounded-xl border bg-card px-5 py-4">
      <p className="text-xs text-muted-foreground">{label}</p>
      <p className={`mt-1 text-2xl font-semibold ${tone === "warn" ? "text-amber-700" : ""}`}>{value}</p>
    </div>
  );
}

/** 从工作流内容里找"遗留/待办"类文字，给首页做提醒。 */
function summarizeWorkflow(content: Record<string, unknown>): string {
  const preferred = ["leftover", "followUp", "nextTime", "todo", "reflection", "notes"];
  for (const key of preferred) {
    const value = content[key];
    if (typeof value === "string" && value.trim()) return value.trim();
  }
  const first = Object.values(content).find((value) => typeof value === "string" && value.trim());
  return typeof first === "string" ? first.trim() : "";
}
