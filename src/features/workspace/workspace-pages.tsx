import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  Archive,
  BookMarked,
  ClipboardList,
  LoaderCircle,
  MessagesSquare,
  NotebookPen,
  Plus,
  RotateCcw,
  Sparkles,
  StepForward,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { core, CoreCommandError } from "@/lib/commands";
import type {
  AdminTask,
  AdminTaskType,
  GrowthLog,
  OpenLesson,
  OpenLessonMaterial,
  OpenLessonObservation,
  OpenLessonReflection,
  Subject,
} from "@/types/contracts";

const PRIORITY_LABEL: Record<number, string> = { 1: "低", 2: "中", 3: "高" };
const STATUS_LABEL: Record<string, string> = {
  todo: "待办",
  doing: "进行中",
  blocked: "受阻",
  done: "已完成",
  cancelled: "已取消",
  draft: "草稿",
  preparing: "准备中",
  taught: "已上课",
  reviewed: "已评课",
  archived: "已归档",
};
const LESSON_TYPE_LABEL: Record<string, string> = {
  school: "校级",
  district: "区级",
  city: "市级",
  demo: "展示课",
  contest: "评比课",
  other: "其他",
};
const MATERIAL_KIND_LABEL: Record<string, string> = {
  plan: "教案",
  slide: "课件",
  handout: "学案",
  experiment: "实验",
  video: "视频",
  photo: "照片",
  other: "其他",
};

function ErrorBar({ error }: { error: CoreCommandError | null }) {
  if (!error) return null;
  return (
    <div className="mb-4 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive">
      [{error.code}] {error.message}
    </div>
  );
}

function MessageBar({ message }: { message: string }) {
  if (!message) return null;
  return (
    <div className="mb-4 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-700">
      {message}
    </div>
  );
}

function useRefresh<T>(loader: () => Promise<T>) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const [loading, setLoading] = useState(true);
  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setData(await loader());
    } catch (cause) {
      setError(
        cause instanceof CoreCommandError
          ? cause
          : new CoreCommandError("E_INTERNAL", "读取失败"),
      );
    } finally {
      setLoading(false);
    }
  }, [loader]);
  useEffect(() => {
    void refresh();
  }, [refresh]);
  return { data, error, loading, refresh, setError };
}

// ================= 行政事务 =================

export function AdminPage() {
  const typesState = useRefresh<AdminTaskType[]>(() => core.adminTypeList());
  const tasksState = useRefresh<AdminTask[]>(() => core.adminTaskList({ includeArchived: true }));
  const [title, setTitle] = useState("");
  const [typeId, setTypeId] = useState("");
  const [dueAt, setDueAt] = useState("");
  const [priority, setPriority] = useState<1 | 2 | 3>(2);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState("");

  const types = typesState.data ?? [];
  const tasks = tasksState.data ?? [];
  const selectedTypeId = types.some((t) => t.id === typeId) ? typeId : types[0]?.id || "";
  const openTasks = tasks.filter((t) => !t.archivedAt);
  const archivedTasks = tasks.filter((t) => t.archivedAt);

  async function createTask(event: FormEvent) {
    event.preventDefault();
    if (!selectedTypeId) return;
    setBusy("create");
    setMessage("");
    try {
      await core.adminTaskUpsert({
        typeId: selectedTypeId,
        title,
        priority,
        dueAt: dueAt || undefined,
        status: "todo",
      });
      setTitle("");
      setDueAt("");
      setMessage("任务已创建");
      await tasksState.refresh();
    } catch (cause) {
      tasksState.setError(
        cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "创建失败"),
      );
    } finally {
      setBusy(null);
    }
  }

  async function cycleStatus(task: AdminTask) {
    setBusy(task.id);
    try {
      const next =
        task.status === "todo" ? "doing" : task.status === "doing" ? "done" : "todo";
      await core.adminTaskUpsert({
        id: task.id,
        typeId: task.typeId,
        title: task.title,
        status: next,
        priority: task.priority,
      });
      await tasksState.refresh();
    } catch (cause) {
      tasksState.setError(
        cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "更新失败"),
      );
    } finally {
      setBusy(null);
    }
  }

  async function archive(task: AdminTask) {
    setBusy(task.id);
    try {
      await core.adminArchiveRun([task.id]);
      setMessage(`《${task.title}》已归档（可在下方恢复）`);
      await tasksState.refresh();
    } catch (cause) {
      tasksState.setError(
        cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "归档失败"),
      );
    } finally {
      setBusy(null);
    }
  }

  async function restore(task: AdminTask) {
    setBusy(task.id);
    try {
      await core.adminTaskRestore(task.id);
      setMessage(`《${task.title}》已恢复`);
      await tasksState.refresh();
    } catch (cause) {
      tasksState.setError(
        cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "恢复失败"),
      );
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="animate-enter mx-auto max-w-[1240px] px-7 py-8">
      <section className="flex items-end justify-between gap-6">
        <div>
          <Badge variant="secondary" className="mb-3">MVP 0.2 · 骨架</Badge>
          <h1 className="text-[28px] font-semibold tracking-tight">行政事务</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            六态任务（待办/进行/受阻/完成/取消）+ 归档只读保护；归档后可单条恢复。
          </p>
        </div>
        <Badge variant="outline">{openTasks.length} 条进行中</Badge>
      </section>

      <ErrorBar error={tasksState.error || typesState.error} />
      <MessageBar message={message} />

      <div className="mt-6 grid grid-cols-[minmax(320px,1fr)_minmax(440px,1.4fr)] gap-5">
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <Plus className="h-4 w-4" /> 新建任务
            </CardTitle>
            <CardDescription>内置四类：班主任日常 / 批改与成绩 / 报表上交 / 会议培训</CardDescription>
          </CardHeader>
          <CardContent>
            <form onSubmit={createTask} className="space-y-3">
              <div className="space-y-1">
                <Label htmlFor="task-title">任务标题</Label>
                <Input id="task-title" value={title} onChange={(e) => setTitle(e.target.value)} required maxLength={120} />
              </div>
              <div className="grid grid-cols-2 gap-3">
                <div className="space-y-1">
                  <Label htmlFor="task-type">类型</Label>
                  <select id="task-type" value={selectedTypeId} onChange={(e) => setTypeId(e.target.value)} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
                    {types.map((t) => <option key={t.id} value={t.id}>{t.name}</option>)}
                  </select>
                </div>
                <div className="space-y-1">
                  <Label htmlFor="task-due">截止日期</Label>
                  <Input id="task-due" type="date" value={dueAt} onChange={(e) => setDueAt(e.target.value)} />
                </div>
              </div>
              <div className="space-y-1">
                <Label>优先级</Label>
                <div className="flex gap-2">
                  {([3, 2, 1] as const).map((level) => (
                    <Button key={level} type="button" size="sm" variant={priority === level ? "default" : "outline"} onClick={() => setPriority(level)}>
                      {PRIORITY_LABEL[level]}
                    </Button>
                  ))}
                </div>
              </div>
              <Button type="submit" disabled={busy !== null || !title.trim()}>
                {busy === "create" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                创建任务
              </Button>
            </form>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2"><ClipboardList className="h-4 w-4" /> 任务列表</CardTitle>
            <CardDescription>点击状态徽章推进：待办 → 进行 → 完成</CardDescription>
          </CardHeader>
          <CardContent className="space-y-2">
            {openTasks.length === 0 ? (
              <p className="text-sm text-muted-foreground">没有进行中的任务。</p>
            ) : (
              openTasks.map((task) => (
                <div key={task.id} className="flex items-center justify-between rounded-lg border border-border px-3 py-2">
                  <div className="min-w-0">
                    <div className="truncate text-sm font-medium">{task.title}</div>
                    <div className="text-xs text-muted-foreground">
                      {task.typeName} · {PRIORITY_LABEL[task.priority]}
                      {task.dueAt ? ` · 截止 ${task.dueAt}` : ""}
                    </div>
                  </div>
                  <div className="flex items-center gap-2">
                    <button type="button" onClick={() => void cycleStatus(task)} disabled={busy === task.id}>
                      <Badge variant={task.status === "done" ? "secondary" : task.status === "blocked" ? "destructive" : "default"}>
                        {STATUS_LABEL[task.status]}
                      </Badge>
                    </button>
                    <Button size="sm" variant="ghost" onClick={() => void archive(task)} disabled={busy === task.id}>
                      <Archive className="h-4 w-4" />
                    </Button>
                  </div>
                </div>
              ))
            )}
          </CardContent>
        </Card>
      </div>

      {archivedTasks.length > 0 ? (
        <section className="mt-7">
          <h2 className="mb-3 text-lg font-semibold">已归档（只读）</h2>
          <div className="space-y-2">
            {archivedTasks.map((task) => (
              <div key={task.id} className="flex items-center justify-between rounded-lg border border-border/60 px-3 py-2 opacity-80">
                <div className="min-w-0">
                  <div className="truncate text-sm">{task.title}</div>
                  <div className="text-xs text-muted-foreground">归档于 {task.archivedAt?.slice(0, 10)}</div>
                </div>
                <Button size="sm" variant="outline" onClick={() => void restore(task)} disabled={busy === task.id}>
                  <RotateCcw className="h-4 w-4" /> 恢复
                </Button>
              </div>
            ))}
          </div>
        </section>
      ) : null}
    </div>
  );
}

// ================= 公开课工作台 =================

export function OpenLessonPage({ subjects }: { subjects: Subject[] }) {
  const lessonsState = useRefresh<OpenLesson[]>(() => core.openlessonList());
  const [title, setTitle] = useState("");
  const [subjectId, setSubjectId] = useState("sub_chem");
  const [lessonType, setLessonType] = useState<OpenLesson["lessonType"]>("school");
  const [lessonDate, setLessonDate] = useState("");
  const [location, setLocation] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [materials, setMaterials] = useState<OpenLessonMaterial[]>([]);
  const [observations, setObservations] = useState<OpenLessonObservation[]>([]);
  const [reflections, setReflections] = useState<OpenLessonReflection[]>([]);
  const [observerName, setObserverName] = useState("");
  const [comments, setComments] = useState("");
  const [reflectionStage, setReflectionStage] = useState<"pre" | "post">("post");
  const [reflectionText, setReflectionText] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState("");

  const lessons = lessonsState.data ?? [];
  const selected = lessons.find((l) => l.id === selectedId) || null;

  const loadDetail = useCallback(async (id: string) => {
    const [m, v, r] = await Promise.all([
      core.openlessonMaterials(id),
      core.openlessonObservations(id),
      core.openlessonReflections(id),
    ]);
    setMaterials(m);
    setObservations(v);
    setReflections(r);
  }, []);

  useEffect(() => {
    if (selectedId) void loadDetail(selectedId).catch(() => undefined);
  }, [selectedId, loadDetail]);

  async function createCase(event: FormEvent) {
    event.preventDefault();
    setBusy("create");
    setMessage("");
    try {
      const created = await core.openlessonUpsert({
        title,
        subjectId,
        lessonType,
        lessonDate: lessonDate || undefined,
        location: location || undefined,
      });
      setTitle("");
      setLocation("");
      setMessage("课例已创建（草稿）");
      setSelectedId(created.id);
      await lessonsState.refresh();
    } catch (cause) {
      lessonsState.setError(
        cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "创建失败"),
      );
    } finally {
      setBusy(null);
    }
  }

  async function advanceStatus(lesson: OpenLesson) {
    setBusy(lesson.id);
    try {
      const next =
        lesson.status === "draft" ? "preparing"
        : lesson.status === "preparing" ? "taught"
        : lesson.status === "taught" ? "reviewed"
        : null;
      if (!next) return;
      await core.openlessonUpdateStatus(lesson.id, next);
      await lessonsState.refresh();
    } catch (cause) {
      lessonsState.setError(
        cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "状态推进失败"),
      );
    } finally {
      setBusy(null);
    }
  }

  async function addObservation() {
    if (!selected) return;
    setBusy("obs");
    try {
      await core.openlessonObservationAdd(selected.id, { observerName, comments });
      setObserverName("");
      setComments("");
      await loadDetail(selected.id);
    } catch (cause) {
      lessonsState.setError(
        cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "评课保存失败"),
      );
    } finally {
      setBusy(null);
    }
  }

  async function saveReflection() {
    if (!selected) return;
    setBusy("ref");
    try {
      await core.openlessonReflectionSave(selected.id, { stage: reflectionStage, content: reflectionText });
      setReflectionText("");
      setMessage("反思已存为新版本（原文保留）");
      await loadDetail(selected.id);
    } catch (cause) {
      lessonsState.setError(
        cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "反思保存失败"),
      );
    } finally {
      setBusy(null);
    }
  }

  const nextStatusLabel: Record<string, string> = {
    draft: "开始准备",
    preparing: "标记已上课",
    taught: "标记已评课",
  };

  return (
    <div className="animate-enter mx-auto max-w-[1240px] px-7 py-8">
      <section className="flex items-end justify-between gap-6">
        <div>
          <Badge variant="secondary" className="mb-3">MVP 0.2 · 骨架</Badge>
          <h1 className="text-[28px] font-semibold tracking-tight">公开课工作台</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            课例生命周期：草稿 → 准备 → 已上课 → 已评课 → 归档；评课与反思只追加不覆盖。
          </p>
        </div>
        <Badge variant="outline">{lessons.length} 个课例</Badge>
      </section>

      <ErrorBar error={lessonsState.error} />
      <MessageBar message={message} />

      <div className="mt-6 grid grid-cols-[minmax(320px,1fr)_minmax(440px,1.4fr)] gap-5">
        <div className="space-y-5">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2"><Plus className="h-4 w-4" /> 新建课例</CardTitle>
              <CardDescription>默认个人空间，草稿状态</CardDescription>
            </CardHeader>
            <CardContent>
              <form onSubmit={createCase} className="space-y-3">
                <div className="space-y-1">
                  <Label htmlFor="ol-title">课例标题</Label>
                  <Input id="ol-title" value={title} onChange={(e) => setTitle(e.target.value)} required maxLength={120} />
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <div className="space-y-1">
                    <Label htmlFor="ol-subject">学科</Label>
                    <select id="ol-subject" value={subjectId} onChange={(e) => setSubjectId(e.target.value)} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
                      {subjects.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
                    </select>
                  </div>
                  <div className="space-y-1">
                    <Label htmlFor="ol-type">级别</Label>
                    <select id="ol-type" value={lessonType} onChange={(e) => setLessonType(e.target.value as OpenLesson["lessonType"])} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
                      {Object.entries(LESSON_TYPE_LABEL).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                    </select>
                  </div>
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <div className="space-y-1">
                    <Label htmlFor="ol-date">上课日期</Label>
                    <Input id="ol-date" type="date" value={lessonDate} onChange={(e) => setLessonDate(e.target.value)} />
                  </div>
                  <div className="space-y-1">
                    <Label htmlFor="ol-loc">地点</Label>
                    <Input id="ol-loc" value={location} onChange={(e) => setLocation(e.target.value)} placeholder="录播教室" />
                  </div>
                </div>
                <Button type="submit" disabled={busy !== null || !title.trim()}>
                  {busy === "create" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                  创建课例
                </Button>
              </form>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2"><BookMarked className="h-4 w-4" /> 课例库</CardTitle>
            </CardHeader>
            <CardContent className="space-y-2">
              {lessons.length === 0 ? (
                <p className="text-sm text-muted-foreground">还没有课例。</p>
              ) : (
                lessons.map((lesson) => (
                  <button key={lesson.id} type="button" onClick={() => setSelectedId(lesson.id)}
                    className={`w-full rounded-lg border px-3 py-2 text-left transition ${lesson.id === selectedId ? "border-primary bg-primary/5" : "border-border hover:bg-secondary"}`}>
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-medium">{lesson.title}</span>
                      <Badge variant="secondary">{LESSON_TYPE_LABEL[lesson.lessonType]}</Badge>
                    </div>
                    <div className="mt-1 text-xs text-muted-foreground">
                      {STATUS_LABEL[lesson.status]} · {lesson.updatedAt.slice(0, 10)}
                    </div>
                  </button>
                ))
              )}
            </CardContent>
          </Card>
        </div>

        <div className="space-y-5">
          {!selected ? (
            <Card><CardContent className="py-8 text-center text-sm text-muted-foreground">左侧选择课例后管理细节。</CardContent></Card>
          ) : (
            <>
              <Card>
                <CardHeader>
                  <CardTitle>{selected.title}</CardTitle>
                  <CardDescription>
                    {LESSON_TYPE_LABEL[selected.lessonType]} · {STATUS_LABEL[selected.status]}
                    {selected.lessonDate ? ` · ${selected.lessonDate}` : ""}
                  </CardDescription>
                </CardHeader>
                <CardContent>
                  {nextStatusLabel[selected.status] ? (
                    <Button size="sm" onClick={() => void advanceStatus(selected)} disabled={busy === selected.id}>
                      {busy === selected.id ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <StepForward className="h-4 w-4" />}
                      {nextStatusLabel[selected.status]}
                    </Button>
                  ) : (
                    <Badge variant="outline">终态（已评课/已归档）</Badge>
                  )}
                </CardContent>
              </Card>

              <Card>
                <CardHeader>
                  <CardTitle className="flex items-center gap-2"><MessagesSquare className="h-4 w-4" /> 评课（{observations.length}）</CardTitle>
                </CardHeader>
                <CardContent className="space-y-3">
                  {observations.map((item) => (
                    <div key={item.id} className="rounded-lg border border-border px-3 py-2">
                      <div className="text-sm font-medium">{item.observerName}{item.observerOrg ? ` · ${item.observerOrg}` : ""}</div>
                      <div className="mt-1 text-xs leading-5 text-muted-foreground">{item.comments}</div>
                    </div>
                  ))}
                  <div className="space-y-2 border-t pt-3">
                    <div className="grid grid-cols-[160px_1fr] gap-2">
                      <Input value={observerName} onChange={(e) => setObserverName(e.target.value)} placeholder="评课人" />
                      <Input value={comments} onChange={(e) => setComments(e.target.value)} placeholder="评课意见" />
                    </div>
                    <Button size="sm" variant="outline" onClick={() => void addObservation()} disabled={busy !== null || !observerName.trim() || !comments.trim()}>
                      {busy === "obs" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null} 添加评课
                    </Button>
                  </div>
                </CardContent>
              </Card>

              <Card>
                <CardHeader>
                  <CardTitle className="flex items-center gap-2"><NotebookPen className="h-4 w-4" /> 教学反思（{reflections.length} 版）</CardTitle>
                  <CardDescription>课前（pre）/ 课后（post）各自追加版本</CardDescription>
                </CardHeader>
                <CardContent className="space-y-3">
                  {reflections.map((item) => (
                    <div key={item.id} className="rounded-lg border border-border px-3 py-2">
                      <Badge variant="secondary">{item.stage === "pre" ? "课前" : "课后"} v{item.versionNo}</Badge>
                      <div className="mt-1 whitespace-pre-wrap text-xs leading-5 text-muted-foreground">{item.content}</div>
                    </div>
                  ))}
                  <div className="space-y-2 border-t pt-3">
                    <div className="flex gap-2">
                      <Button size="sm" variant={reflectionStage === "pre" ? "default" : "outline"} onClick={() => setReflectionStage("pre")}>课前</Button>
                      <Button size="sm" variant={reflectionStage === "post" ? "default" : "outline"} onClick={() => setReflectionStage("post")}>课后</Button>
                    </div>
                    <textarea value={reflectionText} onChange={(e) => setReflectionText(e.target.value)} rows={3}
                      className="w-full rounded-lg border border-input bg-background px-3 py-2 text-sm"
                      placeholder="写下这一课的反思…" />
                    <Button size="sm" onClick={() => void saveReflection()} disabled={busy !== null || !reflectionText.trim()}>
                      {busy === "ref" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null} 存为新版本
                    </Button>
                  </div>
                </CardContent>
              </Card>

              {materials.length > 0 ? (
                <Card>
                  <CardHeader>
                    <CardTitle>材料（{materials.length}）</CardTitle>
                  </CardHeader>
                  <CardContent className="space-y-1 text-sm">
                    {materials.map((m) => (
                      <div key={m.id} className="text-muted-foreground">
                        {MATERIAL_KIND_LABEL[m.kind]}{m.title ? ` · ${m.title}` : ""}
                      </div>
                    ))}
                  </CardContent>
                </Card>
              ) : null}
            </>
          )}
        </div>
      </div>
    </div>
  );
}

// ================= 成长记录 =================

export function GrowthPage() {
  const logState = useRefresh<GrowthLog[]>(() => core.growthLogList(200));
  const [title, setTitle] = useState("");
  const [kind, setKind] = useState<"manual_note" | "milestone" | "reflection">("manual_note");
  const [detail, setDetail] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState("");

  const entries = logState.data ?? [];

  async function add(event: FormEvent) {
    event.preventDefault();
    setBusy("add");
    setMessage("");
    try {
      await core.growthLogAdd(kind, title, detail.trim() ? { text: detail.trim() } : undefined);
      setTitle("");
      setDetail("");
      setMessage("记录已写入成长日志");
      await logState.refresh();
    } catch (cause) {
      logState.setError(
        cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "写入失败"),
      );
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="animate-enter mx-auto max-w-[1000px] px-7 py-8">
      <section className="flex items-end justify-between gap-6">
        <div>
          <Badge variant="secondary" className="mb-3">MVP 0.3 · 基础设施</Badge>
          <h1 className="text-[28px] font-semibold tracking-tight">成长记录</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            手动日志先行；自动画像（usage_events / profile_items）已在库里积累数据，阈值算法明天讨论后接上。
          </p>
        </div>
        <Badge variant="outline">{entries.length} 条记录</Badge>
      </section>

      <ErrorBar error={logState.error} />
      <MessageBar message={message} />

      <div className="mt-6 grid grid-cols-[minmax(300px,1fr)_minmax(380px,1.3fr)] gap-5">
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2"><Sparkles className="h-4 w-4" /> 写一条</CardTitle>
            <CardDescription>手动笔记 / 里程碑 / 教学反思</CardDescription>
          </CardHeader>
          <CardContent>
            <form onSubmit={add} className="space-y-3">
              <div className="space-y-1">
                <Label>类型</Label>
                <div className="flex gap-2">
                  {([["manual_note", "笔记"], ["milestone", "里程碑"], ["reflection", "反思"]] as const).map(([value, label]) => (
                    <Button key={value} type="button" size="sm" variant={kind === value ? "default" : "outline"} onClick={() => setKind(value)}>
                      {label}
                    </Button>
                  ))}
                </div>
              </div>
              <div className="space-y-1">
                <Label htmlFor="growth-title">标题</Label>
                <Input id="growth-title" value={title} onChange={(e) => setTitle(e.target.value)} required maxLength={120} />
              </div>
              <div className="space-y-1">
                <Label htmlFor="growth-detail">内容（可选）</Label>
                <textarea id="growth-detail" value={detail} onChange={(e) => setDetail(e.target.value)} rows={4}
                  className="w-full rounded-lg border border-input bg-background px-3 py-2 text-sm" />
              </div>
              <Button type="submit" disabled={busy !== null || !title.trim()}>
                {busy === "add" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                写入日志
              </Button>
            </form>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>成长日志</CardTitle>
            <CardDescription>按时间倒序，最多显示 200 条</CardDescription>
          </CardHeader>
          <CardContent className="max-h-[480px] space-y-2 overflow-y-auto">
            {entries.length === 0 ? (
              <p className="text-sm text-muted-foreground">还没有记录。</p>
            ) : (
              entries.map((entry) => (
                <div key={entry.id} className="rounded-lg border border-border px-3 py-2">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-sm font-medium">{entry.title}</span>
                    <Badge variant="secondary">
                      {entry.kind === "milestone" ? "里程碑" : entry.kind === "reflection" ? "反思" : "笔记"}
                    </Badge>
                  </div>
                  {entry.detail && typeof entry.detail === "object" && "text" in (entry.detail as Record<string, unknown>) ? (
                    <div className="mt-1 whitespace-pre-wrap text-xs leading-5 text-muted-foreground">
                      {String((entry.detail as Record<string, unknown>).text)}
                    </div>
                  ) : null}
                  <div className="mt-1 text-xs text-muted-foreground">{entry.at.replace("T", " ").slice(0, 19)}</div>
                </div>
              ))
            )}
          </CardContent>
        </Card>
      </div>
    </div>
  );
}
