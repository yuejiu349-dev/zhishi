import { useEffect, useMemo, useState, type FormEvent } from "react";
import { FilePlus2, History, LoaderCircle, Save, Star } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { core, CoreCommandError } from "@/lib/commands";
import type {
  ClassRoom,
  Lesson,
  LessonVersion,
  Semester,
  Subject,
} from "@/types/contracts";

type Props = {
  subjects: Subject[];
  classes: ClassRoom[];
  semesters: Semester[];
  onChanged: () => Promise<void>;
};

const SOURCE_LABEL: Record<LessonVersion["source"], string> = {
  manual: "手动",
  ai_draft: "AI 草稿",
  ai_edited: "AI 修改",
  import: "导入",
};

export function LessonsPanel({ subjects, classes, semesters, onChanged }: Props) {
  const [title, setTitle] = useState("");
  const [subjectId, setSubjectId] = useState("sub_chem");
  const [scopeType, setScopeType] = useState<"personal" | "class">("personal");
  const [scopeId, setScopeId] = useState("");
  const [lessonDate, setLessonDate] = useState("");
  const [lessons, setLessons] = useState<Lesson[]>([]);
  const [selectedLessonId, setSelectedLessonId] = useState<string | null>(null);
  const [versions, setVersions] = useState<LessonVersion[]>([]);
  const [selectedVersionId, setSelectedVersionId] = useState<string | null>(null);
  const [draftContent, setDraftContent] = useState("");
  const [busy, setBusy] = useState<"create" | "save" | "setCurrent" | null>(null);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const [message, setMessage] = useState("");

  const activeClasses = useMemo(() => classes.filter((item) => item.status === "active"), [classes]);

  useEffect(() => {
    let cancelled = false;
    core
      .lessonList()
      .then((result) => {
        if (!cancelled) setLessons(result);
      })
      .catch((cause) => {
        if (!cancelled) setError(asError(cause, "教案列表读取失败"));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const selectedLesson = lessons.find((item) => item.id === selectedLessonId) || null;
  const selectedVersion =
    versions.find((item) => item.id === selectedVersionId) ||
    versions.find((item) => item.id === selectedLesson?.currentVersionId) ||
    versions[0] ||
    null;

  useEffect(() => {
    if (!selectedLessonId) {
      setVersions([]);
      setSelectedVersionId(null);
      return;
    }
    let cancelled = false;
    core
      .lessonVersionList(selectedLessonId)
      .then((result) => {
        if (!cancelled) setVersions(result);
      })
      .catch((cause) => {
        if (!cancelled) setError(asError(cause, "版本列表读取失败"));
      });
    return () => {
      cancelled = true;
    };
  }, [selectedLessonId]);

  async function createLesson(event: FormEvent) {
    event.preventDefault();
    setBusy("create");
    setError(null);
    setMessage("");
    try {
      const created = await core.lessonCreate({
        title,
        subjectId,
        scopeType,
        scopeId: scopeType === "class" ? scopeId : undefined,
        semesterId: semesters.find((item) => item.isCurrent)?.id,
        lessonDate: lessonDate || undefined,
      });
      setTitle("");
      setLessonDate("");
      setMessage(`教案《${created.title}》已创建`);
      setLessons(await core.lessonList());
      setSelectedLessonId(created.id);
      await onChanged();
    } catch (cause) {
      setError(asError(cause, "教案创建失败"));
    } finally {
      setBusy(null);
    }
  }

  async function saveVersion() {
    if (!selectedLesson) return;
    setBusy("save");
    setError(null);
    try {
      const parsed = draftContent.trim()
        ? (JSON.parse(draftContent) as Record<string, unknown>)
        : {};
      const saved = await core.lessonSaveVersion({
        lessonId: selectedLesson.id,
        content: parsed,
        source: "manual",
        parentVersionId: selectedVersion?.id,
      });
      setMessage(`已保存版本 v${saved.versionNo}，旧版本保留可回看`);
      setDraftContent("");
      setVersions(await core.lessonVersionList(selectedLesson.id));
      setLessons(await core.lessonList());
      setSelectedVersionId(saved.versionId);
    } catch (cause) {
      setError(
        cause instanceof SyntaxError
          ? new CoreCommandError("E_VALIDATION", "教案内容必须是合法 JSON")
          : asError(cause, "版本保存失败"),
      );
    } finally {
      setBusy(null);
    }
  }

  async function setCurrentVersion(versionId: string) {
    if (!selectedLesson) return;
    setBusy("setCurrent");
    setError(null);
    try {
      await core.lessonSetCurrentVersion(selectedLesson.id, versionId);
      setMessage("当前版本已切换");
      setLessons(await core.lessonList());
    } catch (cause) {
      setError(asError(cause, "当前版本设置失败"));
    } finally {
      setBusy(null);
    }
  }

  return (
    <section className="mt-7">
      <div className="mb-4 flex items-end justify-between">
        <div>
          <h2 className="text-lg font-semibold">教案与版本（T6）</h2>
          <p className="mt-1 text-xs text-muted-foreground">
            版本只追加不覆盖；当前版本指针由数据库触发器校验归属
          </p>
        </div>
        <Badge variant="outline">{lessons.length} 份教案</Badge>
      </div>

      {error ? (
        <div className="mb-4 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive">
          [{error.code}] {error.message}
        </div>
      ) : null}
      {message ? (
        <div className="mb-4 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-700">
          {message}
        </div>
      ) : null}

      <div className="grid grid-cols-[minmax(320px,1fr)_minmax(420px,1.5fr)] gap-5">
        <div className="space-y-5">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <FilePlus2 className="h-4 w-4" /> 新建教案
              </CardTitle>
              <CardDescription>默认存入个人空间；选班级则写入班级空间</CardDescription>
            </CardHeader>
            <CardContent>
              <form onSubmit={createLesson} className="space-y-3">
                <div className="space-y-1">
                  <Label htmlFor="lesson-title">教案标题</Label>
                  <Input
                    id="lesson-title"
                    value={title}
                    onChange={(event) => setTitle(event.target.value)}
                    placeholder="例：氧气的实验室制法"
                    maxLength={100}
                    required
                  />
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <div className="space-y-1">
                    <Label htmlFor="lesson-subject">学科</Label>
                    <select
                      id="lesson-subject"
                      value={subjectId}
                      onChange={(event) => setSubjectId(event.target.value)}
                      className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                    >
                      {subjects.map((subject) => (
                        <option key={subject.id} value={subject.id}>
                          {subject.name}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div className="space-y-1">
                    <Label htmlFor="lesson-date">上课日期（可选）</Label>
                    <Input
                      id="lesson-date"
                      type="date"
                      value={lessonDate}
                      onChange={(event) => setLessonDate(event.target.value)}
                    />
                  </div>
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <div className="space-y-1">
                    <Label htmlFor="lesson-scope">归属空间</Label>
                    <select
                      id="lesson-scope"
                      value={scopeType}
                      onChange={(event) => setScopeType(event.target.value as "personal" | "class")}
                      className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                    >
                      <option value="personal">个人空间</option>
                      <option value="class">班级空间</option>
                    </select>
                  </div>
                  <div className="space-y-1">
                    <Label htmlFor="lesson-class">班级</Label>
                    <select
                      id="lesson-class"
                      value={scopeId}
                      onChange={(event) => setScopeId(event.target.value)}
                      disabled={scopeType !== "class"}
                      className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm disabled:opacity-50"
                    >
                      <option value="">—</option>
                      {activeClasses.map((classRoom) => (
                        <option key={classRoom.id} value={classRoom.id}>
                          {classRoom.name}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
                <Button type="submit" disabled={busy !== null || !title.trim()}>
                  {busy === "create" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                  创建教案
                </Button>
              </form>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>教案库</CardTitle>
              <CardDescription>最近更新的教案排在最前</CardDescription>
            </CardHeader>
            <CardContent className="space-y-2">
              {lessons.length === 0 ? (
                <p className="text-sm text-muted-foreground">还没有教案。先在左侧创建一份。</p>
              ) : (
                lessons.map((lesson) => (
                  <button
                    key={lesson.id}
                    type="button"
                    onClick={() => setSelectedLessonId(lesson.id)}
                    className={`w-full rounded-lg border px-3 py-2 text-left transition ${
                      lesson.id === selectedLessonId
                        ? "border-primary bg-primary/5"
                        : "border-border hover:bg-secondary"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-medium">{lesson.title}</span>
                      <Badge variant={lesson.scopeType === "personal" ? "secondary" : "outline"}>
                        {lesson.scopeType === "personal"
                          ? "个人"
                          : lesson.scopeType === "class"
                            ? "班级"
                            : "学校"}
                      </Badge>
                    </div>
                    <div className="mt-1 flex items-center gap-2 text-xs text-muted-foreground">
                      <span>v{lesson.versionCount}</span>
                      {lesson.currentVersionId ? (
                        <span className="inline-flex items-center gap-1">
                          <Star className="h-3 w-3" /> 已定当前版本
                        </span>
                      ) : (
                        <span>未定当前版本</span>
                      )}
                      <span>{lesson.updatedAt.slice(0, 10)}</span>
                    </div>
                  </button>
                ))
              )}
            </CardContent>
          </Card>
        </div>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <History className="h-4 w-4" /> 版本管理
            </CardTitle>
            <CardDescription>
              {selectedLesson
                ? `《${selectedLesson.title}》共 ${versions.length} 个版本`
                : "先选择一份教案"}
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-4">
            {!selectedLesson ? (
              <p className="text-sm text-muted-foreground">在左侧选择教案后查看版本。</p>
            ) : (
              <>
                <div className="max-h-64 space-y-2 overflow-y-auto pr-1">
                  {versions.map((version) => (
                    <div
                      key={version.id}
                      className={`rounded-lg border px-3 py-2 ${
                        version.id === selectedVersion?.id
                          ? "border-primary bg-primary/5"
                          : "border-border"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <button
                          type="button"
                          className="font-medium hover:underline"
                          onClick={() => setSelectedVersionId(version.id)}
                        >
                          v{version.versionNo} · {SOURCE_LABEL[version.source]}
                          {version.title ? ` · ${version.title}` : ""}
                        </button>
                        {selectedLesson.currentVersionId === version.id ? (
                          <Badge variant="secondary">当前版本</Badge>
                        ) : (
                          <Button
                            size="sm"
                            variant="outline"
                            disabled={busy !== null}
                            onClick={() => void setCurrentVersion(version.id)}
                          >
                            设为当前
                          </Button>
                        )}
                      </div>
                      <div className="mt-1 text-xs text-muted-foreground">
                        {version.createdAt.replace("T", " ").slice(0, 19)}
                        {version.note ? ` · ${version.note}` : ""}
                      </div>
                    </div>
                  ))}
                </div>

                {selectedVersion ? (
                  <div className="rounded-lg border border-border bg-muted/40 px-3 py-2">
                    <div className="text-xs font-medium text-muted-foreground">
                      当前查看 v{selectedVersion.versionNo} 的内容
                    </div>
                    <pre className="mt-1 max-h-40 overflow-auto whitespace-pre-wrap text-xs leading-5">
                      {JSON.stringify(selectedVersion.content, null, 2)}
                    </pre>
                  </div>
                ) : null}

                <div className="space-y-2">
                  <Label htmlFor="lesson-content">新版本内容（JSON，旧版本永不覆盖）</Label>
                  <textarea
                    id="lesson-content"
                    value={draftContent}
                    onChange={(event) => setDraftContent(event.target.value)}
                    rows={5}
                    placeholder='{"objectives": "…", "keyPoints": ["…"], "homework": "…"}'
                    className="w-full rounded-lg border border-input bg-background px-3 py-2 text-sm font-mono"
                  />
                  <Button onClick={() => void saveVersion()} disabled={busy !== null}>
                    {busy === "save" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Save className="h-4 w-4" />}
                    追加为新版本
                  </Button>
                </div>
              </>
            )}
          </CardContent>
        </Card>
      </div>
    </section>
  );
}

function asError(cause: unknown, fallback: string): CoreCommandError {
  return cause instanceof CoreCommandError
    ? cause
    : new CoreCommandError("E_INTERNAL", fallback);
}
