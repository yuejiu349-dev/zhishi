import { useCallback, useEffect, useState } from "react";
import {
  ArrowLeft,
  BookOpen,
  CheckCircle2,
  History,
  Link2,
  LoaderCircle,
  NotebookPen,
  PackageOpen,
  Save,
  Unlink,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { core, CoreCommandError } from "@/lib/commands";
import { todayString, weekdayLabel } from "@/lib/dates";
import type {
  Chapter,
  ClassSession,
  Lesson,
  SessionLeftovers,
  TeachingMaterial,
} from "@/types/contracts";

const MATERIAL_KINDS: { value: string; label: string }[] = [
  { value: "doc", label: "文档" },
  { value: "slide", label: "课件" },
  { value: "video", label: "视频" },
  { value: "image", label: "图片" },
  { value: "link", label: "链接" },
  { value: "experiment", label: "实验" },
  { value: "other", label: "其他" },
];

type SessionWorkspaceProps = {
  sessionId: string;
  onBack: () => void;
};

/// 课程工作区：一节课的教案（版本快照）、材料、班级进度与课前/课中/课后记录都在这里完成。
export function SessionWorkspace({ sessionId, onBack }: SessionWorkspaceProps) {
  const [session, setSession] = useState<ClassSession | null>(null);
  const [leftovers, setLeftovers] = useState<SessionLeftovers | null>(null);
  const [lessons, setLessons] = useState<Lesson[]>([]);
  const [chapters, setChapters] = useState<Chapter[]>([]);
  const [materials, setMaterials] = useState<TeachingMaterial[]>([]);
  const [allMaterials, setAllMaterials] = useState<TeachingMaterial[]>([]);
  const [linkLessonId, setLinkLessonId] = useState("");
  const [linkChapterId, setLinkChapterId] = useState("");
  const [linkMaterialId, setLinkMaterialId] = useState("");
  const [newMaterial, setNewMaterial] = useState({ title: "", kind: "doc", url: "" });
  const [prepStatus, setPrepStatus] = useState("todo");
  const [prepNote, setPrepNote] = useState("");
  const [record, setRecord] = useState({
    actualProgress: "",
    unfinished: "",
    observations: "",
    homework: "",
    reflection: "",
    nextAdjustments: "",
    classAdjustments: "",
  });
  const [postTaskTitle, setPostTaskTitle] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");

  const refresh = useCallback(async () => {
    const data = await core.sessionGet(sessionId);
    setSession(data);
    setPrepStatus(data.prepStatus);
    setPrepNote(data.prepNote ?? "");
    setRecord({
      actualProgress: data.actualProgress ?? "",
      unfinished: data.unfinished ?? "",
      observations: data.observations ?? "",
      homework: data.homework ?? "",
      reflection: data.reflection ?? "",
      nextAdjustments: data.nextAdjustments ?? "",
      classAdjustments: data.classAdjustments ?? "",
    });
    const [left, mats, lessonRows, materialRows] = await Promise.all([
      core.sessionLeftovers(sessionId),
      core.sessionMaterialList(sessionId),
      core.lessonList(data.subjectId ? { subjectId: data.subjectId } : {}),
      core.materialList({}),
    ]);
    setLeftovers(left);
    setMaterials(mats);
    setLessons(lessonRows);
    setAllMaterials(materialRows);
  }, [sessionId]);

  useEffect(() => {
    let cancelled = false;
    refresh().catch((cause) => {
      if (!cancelled) setError(errorText(cause, "读取课程工作区失败"));
    });
    return () => {
      cancelled = true;
    };
  }, [refresh]);

  useEffect(() => {
    const lesson = lessons.find((item) => item.id === linkLessonId);
    if (lesson?.textbookId) {
      core
        .chapterList(lesson.textbookId)
        .then(setChapters)
        .catch(() => setChapters([]));
    } else {
      setChapters([]);
    }
  }, [linkLessonId, lessons]);

  async function run(key: string, action: () => Promise<void>, fallback: string, okText?: string) {
    setBusy(key);
    setError("");
    setMessage("");
    try {
      await action();
      await refresh();
      if (okText) setMessage(okText);
    } catch (cause) {
      setError(errorText(cause, fallback));
    } finally {
      setBusy(null);
    }
  }

  if (!session) {
    return (
      <div className="mx-auto max-w-[1100px] px-7 py-8">
        <Button variant="ghost" onClick={onBack}>
          <ArrowLeft className="h-4 w-4" /> 返回课程表
        </Button>
        {error ? (
          <div className="mt-5 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive">{error}</div>
        ) : (
          <p className="mt-6 flex items-center gap-2 text-sm text-muted-foreground">
            <LoaderCircle className="h-4 w-4 animate-spin" /> 正在打开课程工作区…
          </p>
        )}
      </div>
    );
  }

  return (
    <div className="animate-enter mx-auto max-w-[1100px] px-7 py-8">
      <Button variant="ghost" onClick={onBack} className="mb-3">
        <ArrowLeft className="h-4 w-4" /> 返回课程表
      </Button>
      <section className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="text-[26px] font-semibold tracking-tight">
            {session.sessionDate}（{weekdayLabel(session.sessionDate)}）· {session.className}{" "}
            {session.subjectName ?? ""}
          </h1>
          <p className="mt-1.5 text-sm text-muted-foreground">
            {session.periodNo ? `第 ${session.periodNo} 节 · ` : ""}
            {session.startTime ?? "--:--"}–{session.endTime ?? "--:--"}
            {session.room ? ` · ${session.room}` : ""}
            {session.substituteName ? ` · 代课：${session.substituteName}` : ""}
          </p>
        </div>
        <div className="flex gap-2">
          <Badge variant={session.status === "done" ? "secondary" : session.status === "cancelled" ? "destructive" : "outline"}>
            {session.status === "done" ? "已上完" : session.status === "cancelled" ? "已停课" : "待上课"}
          </Badge>
          <Badge variant="outline">
            {session.sessionKind === "makeup" ? "补课" : session.sessionKind === "exam" ? "考试" : session.sessionKind === "activity" ? "活动" : "常规课"}
          </Badge>
          {session.status === "planned" ? (
            <Button
              size="sm"
              disabled={busy !== null}
              onClick={() => void run("complete", async () => {
                await core.sessionComplete(session.id);
              }, "标记完成失败", "已标记为已上完，备课任务同步完成")}
            >
              <CheckCircle2 className="h-4 w-4" /> 标记已上完
            </Button>
          ) : null}
        </div>
      </section>

      {error ? (
        <div className="mt-5 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive">{error}</div>
      ) : null}
      {message ? (
        <div className="mt-5 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-700">{message}</div>
      ) : null}

      {leftovers?.previousSessionId ? (
        <Card className="mt-6 border-primary/30 bg-primary/5 shadow-none">
          <CardHeader className="pb-2">
            <CardTitle className="flex items-center gap-2 text-base">
              <History className="h-4 w-4" /> 上次同班同科遗留（{leftovers.previousDate}）
            </CardTitle>
          </CardHeader>
          <CardContent className="space-y-1 text-sm leading-6">
            {leftovers.lessonTitle ? <p>上次课题：《{leftovers.lessonTitle}》</p> : null}
            {leftovers.actualProgress ? <p>实际进度：{leftovers.actualProgress}</p> : null}
            {leftovers.unfinished ? <p>未讲完：{leftovers.unfinished}</p> : null}
            {leftovers.nextAdjustments ? <p>下次调整：{leftovers.nextAdjustments}</p> : null}
            {leftovers.observations ? <p>学情观察：{leftovers.observations}</p> : null}
            {!leftovers.actualProgress && !leftovers.unfinished && !leftovers.nextAdjustments && !leftovers.observations ? (
              <p className="text-muted-foreground">上次课没有留下文字记录。</p>
            ) : null}
          </CardContent>
        </Card>
      ) : null}

      <div className="mt-6 grid grid-cols-[minmax(340px,1fr)_minmax(340px,1fr)] gap-5">
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <BookOpen className="h-4 w-4" /> 教案与版本快照
            </CardTitle>
            <CardDescription>
              关联教案时冻结当时的版本；之后修改教案不会改变本节课的记录
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            {session.lessonId ? (
              <div className="rounded-lg border border-border px-3 py-2 text-sm">
                <div className="font-medium">《{session.lessonTitle}》</div>
                <div className="mt-0.5 text-xs text-muted-foreground">
                  版本快照：{session.lessonVersionNo ? `v${session.lessonVersionNo}` : "—"}
                  {session.chapterTitle ? ` · 章节：${session.chapterTitle}` : ""}
                </div>
              </div>
            ) : (
              <p className="text-sm text-muted-foreground">尚未关联教案。</p>
            )}
            <div className="space-y-2">
              <Label htmlFor="ws-lesson">选择教案</Label>
              <select
                id="ws-lesson"
                value={linkLessonId}
                onChange={(event) => setLinkLessonId(event.target.value)}
                className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
              >
                <option value="">— 请选择教案 —</option>
                {lessons.map((lesson) => (
                  <option key={lesson.id} value={lesson.id}>
                    {lesson.title}
                  </option>
                ))}
              </select>
              {chapters.length ? (
                <>
                  <Label htmlFor="ws-chapter">章节（可选）</Label>
                  <select
                    id="ws-chapter"
                    value={linkChapterId}
                    onChange={(event) => setLinkChapterId(event.target.value)}
                    className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                  >
                    <option value="">— 沿用教案章节 —</option>
                    {chapters.map((chapter) => (
                      <option key={chapter.id} value={chapter.id}>
                        {"　".repeat(chapter.depth)}{chapter.title}
                      </option>
                    ))}
                  </select>
                </>
              ) : null}
              <Button
                disabled={busy !== null || !linkLessonId || session.status === "cancelled"}
                onClick={() => void run("link-lesson", async () => {
                  await core.sessionLinkLesson(session.id, linkLessonId, linkChapterId || undefined);
                }, "关联教案失败", "教案已关联并冻结当前版本")}
              >
                <Link2 className="h-4 w-4" /> 关联到本节课
              </Button>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <PackageOpen className="h-4 w-4" /> 本节课材料
            </CardTitle>
            <CardDescription>从材料库挂接，或新建一条材料（链接/附件说明）后自动挂接</CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            {materials.length === 0 ? (
              <p className="text-sm text-muted-foreground">暂无材料。</p>
            ) : (
              materials.map((material) => (
                <div key={material.id} className="flex items-center justify-between rounded-lg border border-border px-3 py-2">
                  <div className="min-w-0">
                    <div className="truncate text-sm font-medium">{material.title}</div>
                    <div className="text-xs text-muted-foreground">
                      {MATERIAL_KINDS.find((k) => k.value === material.kind)?.label ?? material.kind}
                      {material.url ? ` · ${material.url}` : ""}
                    </div>
                  </div>
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={busy !== null}
                    onClick={() => void run(`unlink-${material.id}`, async () => {
                      await core.sessionMaterialUnlink(session.id, material.id);
                    }, "解除材料挂接失败")}
                    aria-label="解除挂接"
                  >
                    <Unlink className="h-4 w-4" />
                  </Button>
                </div>
              ))
            )}
            <div className="flex gap-2">
              <select
                value={linkMaterialId}
                onChange={(event) => setLinkMaterialId(event.target.value)}
                className="h-10 flex-1 rounded-lg border border-input bg-background px-3 text-sm"
                aria-label="从材料库选择"
              >
                <option value="">— 从材料库选择 —</option>
                {allMaterials
                  .filter((item) => !materials.some((m) => m.id === item.id))
                  .map((item) => (
                    <option key={item.id} value={item.id}>{item.title}</option>
                  ))}
              </select>
              <Button
                variant="outline"
                disabled={busy !== null || !linkMaterialId}
                onClick={() => void run("link-material", async () => {
                  await core.sessionMaterialLink(session.id, linkMaterialId);
                  setLinkMaterialId("");
                }, "挂接材料失败")}
              >
                挂接
              </Button>
            </div>
            <div className="grid grid-cols-[1fr_110px] gap-2">
              <Input
                value={newMaterial.title}
                onChange={(event) => setNewMaterial((cur) => ({ ...cur, title: event.target.value }))}
                placeholder="新建材料标题"
              />
              <select
                value={newMaterial.kind}
                onChange={(event) => setNewMaterial((cur) => ({ ...cur, kind: event.target.value }))}
                className="h-10 rounded-lg border border-input bg-background px-2 text-sm"
                aria-label="材料类型"
              >
                {MATERIAL_KINDS.map((kind) => (
                  <option key={kind.value} value={kind.value}>{kind.label}</option>
                ))}
              </select>
            </div>
            <Input
              value={newMaterial.url}
              onChange={(event) => setNewMaterial((cur) => ({ ...cur, url: event.target.value }))}
              placeholder="材料链接（可选，如局域网地址或说明）"
            />
            <Button
              variant="outline"
              disabled={busy !== null || !newMaterial.title.trim()}
              onClick={() => void run("new-material", async () => {
                const created = await core.materialCreate({
                  title: newMaterial.title.trim(),
                  kind: newMaterial.kind,
                  url: newMaterial.url.trim() || undefined,
                  subjectId: session.subjectId ?? undefined,
                });
                await core.sessionMaterialLink(session.id, created.id);
                setNewMaterial({ title: "", kind: "doc", url: "" });
              }, "新建材料失败", "材料已创建并挂接到本节课")}
            >
              新建并挂接
            </Button>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <NotebookPen className="h-4 w-4" /> 课前准备
            </CardTitle>
            <CardDescription>备课状态与准备说明；状态改为完成时，今日清单里的备课任务会同步完成</CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            <div className="space-y-1">
              <Label htmlFor="ws-prep-status">备课状态</Label>
              <select
                id="ws-prep-status"
                value={prepStatus}
                onChange={(event) => setPrepStatus(event.target.value)}
                className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
              >
                <option value="todo">待备课</option>
                <option value="doing">备课中</option>
                <option value="done">已备好</option>
              </select>
            </div>
            <div className="space-y-1">
              <Label htmlFor="ws-prep-note">准备说明</Label>
              <textarea
                id="ws-prep-note"
                value={prepNote}
                onChange={(event) => setPrepNote(event.target.value)}
                rows={3}
                className="w-full rounded-lg border border-input bg-background px-3 py-2 text-sm"
                placeholder="例：需提前准备试管、稀盐酸；课件第 12 页例题换成本地数据"
              />
            </div>
            <Button
              disabled={busy !== null}
              onClick={() => void run("prep", async () => {
                await core.sessionUpdatePrep({
                  sessionId: session.id,
                  prepStatus,
                  prepNote,
                });
              }, "保存课前准备失败", "课前准备已保存")}
            >
              <Save className="h-4 w-4" /> 保存课前准备
            </Button>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <NotebookPen className="h-4 w-4" /> 课堂与课后记录
            </CardTitle>
            <CardDescription>实际进度与未讲完内容会成为下一节同班同科课的「上次遗留」</CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            {(
              [
                ["actualProgress", "实际上课进度"],
                ["unfinished", "未讲完的内容"],
                ["observations", "学情观察"],
                ["homework", "布置的作业"],
                ["reflection", "课后反思"],
                ["nextAdjustments", "下次课调整"],
                ["classAdjustments", "班级管理调整"],
              ] as const
            ).map(([key, label]) => (
              <div key={key} className="space-y-1">
                <Label htmlFor={`ws-${key}`}>{label}</Label>
                <textarea
                  id={`ws-${key}`}
                  value={record[key]}
                  onChange={(event) => setRecord((cur) => ({ ...cur, [key]: event.target.value }))}
                  rows={2}
                  className="w-full rounded-lg border border-input bg-background px-3 py-2 text-sm"
                />
              </div>
            ))}
            <Button
              disabled={busy !== null}
              onClick={() => void run("record", async () => {
                await core.sessionUpdateRecord({
                  sessionId: session.id,
                  actualProgress: record.actualProgress,
                  unfinished: record.unfinished,
                  observations: record.observations,
                  homework: record.homework,
                  reflection: record.reflection,
                  nextAdjustments: record.nextAdjustments,
                  classAdjustments: record.classAdjustments,
                });
              }, "保存课堂记录失败", "课堂记录已保存")}
            >
              <Save className="h-4 w-4" /> 保存记录
            </Button>
            <div className="flex gap-2 border-t pt-3">
              <Input
                value={postTaskTitle}
                onChange={(event) => setPostTaskTitle(event.target.value)}
                placeholder="课后跟进任务，如：批改三班实验报告"
              />
              <Button
                variant="outline"
                disabled={busy !== null || !postTaskTitle.trim()}
                onClick={() => void run("post-task", async () => {
                  await core.workTaskCreate({
                    category: "teaching",
                    title: postTaskTitle.trim(),
                    sessionId: session.id,
                    classId: session.classId,
                    dueAt: `${todayString()}T23:59:00`,
                  });
                  setPostTaskTitle("");
                }, "创建课后任务失败", "课后任务已加入今日工作清单")}
              >
                建课后任务
              </Button>
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  );
}

function errorText(cause: unknown, fallback: string): string {
  return cause instanceof CoreCommandError ? `[${cause.code}] ${cause.message}` : fallback;
}
