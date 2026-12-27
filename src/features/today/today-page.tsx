import { useCallback, useEffect, useState } from "react";
import {
  AlarmClock,
  BookOpenCheck,
  CalendarCheck2,
  CheckCircle2,
  ClipboardList,
  LoaderCircle,
  NotebookPen,
  Sparkles,
  Trash2,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { AiAssistant, type AiPreset } from "@/features/ai/ai-assistant";
import { core, CoreCommandError } from "@/lib/commands";
import { addDays, todayString, tomorrowDueAt, weekdayLabel } from "@/lib/dates";
import type { ClassSession, QuickNote, TodayCounts, WorkTask } from "@/types/contracts";

const CATEGORY_LABELS: Record<string, string> = {
  prep: "备课",
  teaching: "教学",
  classwork: "班级事务",
  admin_research: "行政教研",
};
const SOURCE_LABELS: Record<string, string> = {
  manual: "手动添加",
  schedule: "课表生成",
  admin: "行政同步",
};

type TodayPageProps = {
  onOpenSession: (sessionId: string) => void;
  onNavigate: (page: "system") => void;
};

export function TodayPage({ onOpenSession, onNavigate }: TodayPageProps) {
  const today = todayString();
  const [counts, setCounts] = useState<TodayCounts | null>(null);
  const [sessions, setSessions] = useState<ClassSession[]>([]);
  const [tasks, setTasks] = useState<WorkTask[]>([]);
  const [notes, setNotes] = useState<QuickNote[]>([]);
  const [noteText, setNoteText] = useState("");
  const [newTaskTitle, setNewTaskTitle] = useState("");
  const [newTaskCategory, setNewTaskCategory] = useState("teaching");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);

  const refresh = useCallback(async () => {
    const [countsData, sessionData, taskData, noteData] = await Promise.all([
      core.todayCounts(today),
      core.sessionListDay(today),
      core.workTaskToday(today),
      core.quickNoteList({ includeFiled: false, limit: 50 }),
    ]);
    setCounts(countsData);
    setSessions(sessionData);
    setTasks(taskData);
    setNotes(noteData);
  }, [today]);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        // 先把未来 7 天的备课任务同步出来，再读取今日数据。
        await core.workTaskSyncPrep(today, addDays(today, 7)).catch(() => undefined);
        await refresh();
      } catch (cause) {
        if (!cancelled) setError(errorText(cause, "读取今日工作台失败"));
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [refresh, today]);

  async function run(key: string, action: () => Promise<void>, fallback: string) {
    setBusy(key);
    setError("");
    try {
      await action();
      await refresh();
    } catch (cause) {
      setError(errorText(cause, fallback));
    } finally {
      setBusy(null);
    }
  }

  const presets: AiPreset[] = [
    {
      id: "organize",
      label: "整理今日工作",
      purpose: "organize_today",
      involvesStudents: false,
      buildMessages: () => [
        {
          role: "user",
          content:
            `请帮我整理今天（${today} ${weekdayLabel(today)}）的工作安排，输出简明的优先级清单。\n` +
            `今日课程：${sessions.length ? sessions.map((s) => `${s.startTime ?? ""} ${s.className} ${s.subjectName ?? ""}《${s.lessonTitle ?? "未关联教案"}》（${statusText(s)}）`).join("；") : "无"}\n` +
            `今日任务：${tasks.length ? tasks.map((t) => `${t.title}（${CATEGORY_LABELS[t.category] ?? t.category}，${t.status === "done" ? "已完成" : "未完成"}）`).join("；") : "无"}`,
        },
      ],
    },
    {
      id: "next_lesson",
      label: "准备下一节课",
      purpose: "prepare_next_lesson",
      involvesStudents: false,
      buildMessages: () => {
        const next = sessions.find((s) => s.status === "planned");
        return [
          {
            role: "user",
            content: next
              ? `我下一节课是今天 ${next.startTime ?? ""} 的 ${next.className} ${next.subjectName ?? ""}，课题《${next.lessonTitle ?? "未定"}》${next.chapterTitle ? `，章节：${next.chapterTitle}` : ""}。请给出这节课的备课要点、易错点提醒和课堂节奏建议。`
              : "我今天暂无待上的课程。请给出一份通用的课前准备检查清单。",
          },
        ];
      },
    },
    {
      id: "prep_notes",
      label: "备课注意事项",
      purpose: "prep_notes",
      involvesStudents: false,
      buildMessages: () => [
        {
          role: "user",
          content:
            `今天我要上的课：${sessions.filter((s) => s.status !== "cancelled").map((s) => `${s.className} ${s.subjectName ?? ""}《${s.lessonTitle ?? "未关联教案"}》`).join("；") || "无"}。` +
            "请按每节课分别列出备课注意事项：实验/材料准备、学生常见误区、时间分配风险。",
        },
      ],
    },
  ];

  return (
    <div className="animate-enter mx-auto max-w-[1240px] px-7 py-8">
      <section className="flex items-end justify-between gap-6">
        <div>
          <Badge variant="secondary" className="mb-3">今日工作台</Badge>
          <h1 className="text-[28px] font-semibold tracking-tight">
            {today} · {weekdayLabel(today)}
          </h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            今天有什么课、要做什么、随手记了什么，一屏看清；点课程卡片进入课程工作区。
          </p>
        </div>
        {loading ? <LoaderCircle className="h-5 w-5 animate-spin text-muted-foreground" /> : null}
      </section>

      {error ? (
        <div className="mt-5 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive">
          {error}
        </div>
      ) : null}

      <section className="mt-6 grid grid-cols-2 gap-4 lg:grid-cols-4">
        <StatCard icon={CalendarCheck2} label="今日课程" value={counts ? `${counts.sessionTotal} 节` : "—"} />
        <StatCard icon={BookOpenCheck} label="待备课" value={counts ? `${counts.prepPending} 节` : "—"} />
        <StatCard icon={ClipboardList} label="今日待办" value={counts ? `${counts.taskTodo} 项` : "—"} />
        <StatCard icon={AlarmClock} label="已超期任务" value={counts ? `${counts.taskOverdue} 项` : "—"} danger={(counts?.taskOverdue ?? 0) > 0} />
      </section>

      <div className="mt-6 grid grid-cols-[minmax(380px,1.2fr)_minmax(340px,1fr)] gap-5">
        <div className="space-y-5">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <CalendarCheck2 className="h-4 w-4" /> 今日课程
              </CardTitle>
              <CardDescription>来自课程表规则与特殊日期调整，点任意一节进入课程工作区</CardDescription>
            </CardHeader>
            <CardContent className="space-y-2">
              {sessions.length === 0 ? (
                <p className="text-sm text-muted-foreground">
                  今天没有课程安排。去「课程表」页添加周课表规则后，这里会自动出现。
                </p>
              ) : (
                sessions.map((session) => (
                  <button
                    key={session.id}
                    type="button"
                    onClick={() => onOpenSession(session.id)}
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
                    <div className="flex shrink-0 gap-1.5">
                      <Badge variant={session.status === "done" ? "secondary" : session.status === "cancelled" ? "destructive" : "outline"}>
                        {statusText(session)}
                      </Badge>
                      <Badge variant="outline">备课{session.prepStatus === "done" ? "完成" : session.prepStatus === "doing" ? "中" : "待办"}</Badge>
                    </div>
                  </button>
                ))
              )}
            </CardContent>
          </Card>

          <AiAssistant presets={presets} onOpenSettings={() => onNavigate("system")} />
        </div>

        <div className="space-y-5">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <ClipboardList className="h-4 w-4" /> 今日工作清单
              </CardTitle>
              <CardDescription>备课任务由课表自动生成；也可以手动添加，完成/顺延都写回库里</CardDescription>
            </CardHeader>
            <CardContent className="space-y-3">
              <form
                className="flex gap-2"
                onSubmit={(event) => {
                  event.preventDefault();
                  if (!newTaskTitle.trim()) return;
                  void run("task-new", async () => {
                    await core.workTaskCreate({
                      category: newTaskCategory,
                      title: newTaskTitle.trim(),
                      dueAt: `${today}T23:59:00`,
                    });
                    setNewTaskTitle("");
                  }, "添加任务失败");
                }}
              >
                <select
                  value={newTaskCategory}
                  onChange={(event) => setNewTaskCategory(event.target.value)}
                  className="h-10 rounded-lg border border-input bg-background px-2 text-sm"
                  aria-label="任务分类"
                >
                  {Object.entries(CATEGORY_LABELS).map(([value, label]) => (
                    <option key={value} value={value}>{label}</option>
                  ))}
                </select>
                <Input
                  value={newTaskTitle}
                  onChange={(event) => setNewTaskTitle(event.target.value)}
                  placeholder="新增今日任务，回车添加"
                />
                <Button type="submit" disabled={busy !== null || !newTaskTitle.trim()}>
                  添加
                </Button>
              </form>
              <div className="space-y-2">
                {tasks.length === 0 ? (
                  <p className="text-sm text-muted-foreground">今天没有待办任务。</p>
                ) : (
                  tasks.map((task) => (
                    <div key={task.id} className="flex items-center justify-between gap-2 rounded-lg border border-border px-3 py-2">
                      <div className="min-w-0">
                        <div className={`truncate text-sm font-medium ${task.status === "done" ? "text-muted-foreground line-through" : ""}`}>
                          {task.title}
                        </div>
                        <div className="mt-0.5 flex flex-wrap gap-1">
                          <Badge variant="secondary">{CATEGORY_LABELS[task.category] ?? task.category}</Badge>
                          <Badge variant="outline">{SOURCE_LABELS[task.source] ?? task.source}</Badge>
                          {task.className ? <Badge variant="outline">{task.className}</Badge> : null}
                          {task.dueAt && task.status !== "done" && task.dueAt.slice(0, 10) < today ? (
                            <Badge variant="destructive">已超期</Badge>
                          ) : null}
                        </div>
                      </div>
                      {task.status !== "done" ? (
                        <div className="flex shrink-0 gap-1.5">
                          <Button
                            size="sm"
                            variant="outline"
                            disabled={busy !== null}
                            onClick={() => void run(`task-done-${task.id}`, async () => {
                              await core.workTaskComplete(task.id);
                            }, "完成任务失败")}
                          >
                            <CheckCircle2 className="h-4 w-4" /> 完成
                          </Button>
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={busy !== null}
                            onClick={() => void run(`task-post-${task.id}`, async () => {
                              await core.workTaskPostpone(task.id, tomorrowDueAt());
                            }, "顺延任务失败")}
                          >
                            顺延一天
                          </Button>
                        </div>
                      ) : (
                        <Badge variant="secondary">已完成</Badge>
                      )}
                    </div>
                  ))
                )}
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <NotebookPen className="h-4 w-4" /> 随手记
              </CardTitle>
              <CardDescription>先记下来，之后一键转成工作任务或记入成长日志</CardDescription>
            </CardHeader>
            <CardContent className="space-y-3">
              <div className="space-y-2">
                <Label htmlFor="quick-note">记一笔</Label>
                <textarea
                  id="quick-note"
                  value={noteText}
                  onChange={(event) => setNoteText(event.target.value)}
                  rows={3}
                  className="w-full rounded-lg border border-input bg-background px-3 py-2 text-sm"
                  placeholder="例：三班今天方程式配平错误率高，下节课先做 5 分钟订正"
                />
                <Button
                  disabled={busy !== null || !noteText.trim()}
                  onClick={() => void run("note-new", async () => {
                    await core.quickNoteCreate(noteText.trim());
                    setNoteText("");
                  }, "保存随手记失败")}
                >
                  {busy === "note-new" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Sparkles className="h-4 w-4" />}
                  记录
                </Button>
              </div>
              <div className="space-y-2">
                {notes.length === 0 ? (
                  <p className="text-sm text-muted-foreground">暂无未归档的随手记。</p>
                ) : (
                  notes.map((note) => (
                    <div key={note.id} className="rounded-lg border border-border px-3 py-2">
                      <p className="whitespace-pre-wrap text-sm leading-6">{note.content}</p>
                      <div className="mt-2 flex flex-wrap items-center gap-1.5">
                        <span className="text-xs text-muted-foreground">{note.createdAt.slice(0, 16).replace("T", " ")}</span>
                        <Button
                          size="sm"
                          variant="outline"
                          disabled={busy !== null}
                          onClick={() => void run(`note-task-${note.id}`, async () => {
                            await core.quickNoteFile(note.id, "work_task");
                          }, "转为任务失败")}
                        >
                          转为任务
                        </Button>
                        <Button
                          size="sm"
                          variant="outline"
                          disabled={busy !== null}
                          onClick={() => void run(`note-growth-${note.id}`, async () => {
                            await core.quickNoteFile(note.id, "growth_log");
                          }, "记入成长日志失败")}
                        >
                          记入成长日志
                        </Button>
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={busy !== null}
                          onClick={() => void run(`note-del-${note.id}`, async () => {
                            await core.quickNoteDelete(note.id);
                          }, "删除随手记失败")}
                          aria-label="删除随手记"
                        >
                          <Trash2 className="h-4 w-4" />
                        </Button>
                      </div>
                    </div>
                  ))
                )}
              </div>
            </CardContent>
          </Card>
        </div>
      </div>
    </div>
  );
}

function statusText(session: ClassSession): string {
  if (session.status === "done") return "已上完";
  if (session.status === "cancelled") return "已停课";
  if (session.sessionKind === "exam") return "考试";
  if (session.sessionKind === "activity") return "活动";
  if (session.sessionKind === "makeup") return "补课";
  return "待上课";
}

function StatCard({
  icon: Icon,
  label,
  value,
  danger,
}: {
  icon: typeof CalendarCheck2;
  label: string;
  value: string;
  danger?: boolean;
}) {
  return (
    <Card className="shadow-none">
      <CardContent className="flex items-center gap-3 p-4">
        <div className={`flex h-10 w-10 items-center justify-center rounded-lg ${danger ? "bg-destructive/10 text-destructive" : "bg-primary/10 text-primary"}`}>
          <Icon className="h-5 w-5" />
        </div>
        <div>
          <div className="text-lg font-semibold leading-6">{value}</div>
          <div className="text-xs text-muted-foreground">{label}</div>
        </div>
      </CardContent>
    </Card>
  );
}

function errorText(cause: unknown, fallback: string): string {
  return cause instanceof CoreCommandError ? `[${cause.code}] ${cause.message}` : fallback;
}
