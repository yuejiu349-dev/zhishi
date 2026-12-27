import { useCallback, useEffect, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  BookMarked,
  FileUp,
  History,
  LoaderCircle,
  Plus,
  Save,
  Trash2,
} from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { core, CoreCommandError } from "@/lib/commands";
import type {
  Chapter,
  ImportChapterRow,
  Lesson,
  LessonVersion,
  Subject,
  Textbook,
} from "@/types/contracts";

/// 教材教案库：教材维护、章节目录维护（含导入）、教案版本查看与恢复。
export function LibraryPanel() {
  const [subjects, setSubjects] = useState<Subject[]>([]);
  const [textbooks, setTextbooks] = useState<Textbook[]>([]);
  const [selectedTextbookId, setSelectedTextbookId] = useState("");
  const [chapters, setChapters] = useState<Chapter[]>([]);
  const [textbookForm, setTextbookForm] = useState({ id: "", subjectId: "", name: "", edition: "", grade: "" });
  const [chapterForm, setChapterForm] = useState({ title: "", parentId: "" });
  const [importText, setImportText] = useState("");
  const [importRows, setImportRows] = useState<ImportChapterRow[] | null>(null);
  const [importWarnings, setImportWarnings] = useState<string[]>([]);
  const [lessons, setLessons] = useState<Lesson[]>([]);
  const [selectedLessonId, setSelectedLessonId] = useState("");
  const [versions, setVersions] = useState<LessonVersion[]>([]);
  const [viewingVersion, setViewingVersion] = useState<LessonVersion | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");

  const refreshTextbooks = useCallback(async () => {
    setTextbooks(await core.textbookList());
  }, []);

  const refreshChapters = useCallback(async (textbookId: string) => {
    setChapters(textbookId ? await core.chapterList(textbookId) : []);
  }, []);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const [subjectRows, textbookRows, lessonRows] = await Promise.all([
          core.subjectList(),
          core.textbookList(),
          core.lessonList({}),
        ]);
        if (cancelled) return;
        setSubjects(subjectRows);
        setTextbooks(textbookRows);
        setLessons(lessonRows);
        if (textbookRows.length && !selectedTextbookId) {
          setSelectedTextbookId(textbookRows[0].id);
        }
      } catch (cause) {
        if (!cancelled) setError(errorText(cause, "读取教材教案库失败"));
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (selectedTextbookId) void refreshChapters(selectedTextbookId).catch(() => undefined);
  }, [selectedTextbookId, refreshChapters]);

  useEffect(() => {
    if (!selectedLessonId) {
      setVersions([]);
      return;
    }
    core
      .lessonVersionList(selectedLessonId)
      .then(setVersions)
      .catch((cause) => setError(errorText(cause, "读取教案版本失败")));
  }, [selectedLessonId]);

  async function run(key: string, action: () => Promise<void>, fallback: string, okText?: string) {
    setBusy(key);
    setError("");
    setMessage("");
    try {
      await action();
      if (okText) setMessage(okText);
    } catch (cause) {
      setError(errorText(cause, fallback));
    } finally {
      setBusy(null);
    }
  }

  const selectedLesson = lessons.find((item) => item.id === selectedLessonId) ?? null;

  return (
    <div className="space-y-5">
      {error ? (
        <div className="rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive">{error}</div>
      ) : null}
      {message ? (
        <div className="rounded-md border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-700">{message}</div>
      ) : null}

      <div className="grid grid-cols-[minmax(320px,1fr)_minmax(380px,1.4fr)] gap-5">
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <BookMarked className="h-4 w-4" /> 教材维护
            </CardTitle>
            <CardDescription>教材由教师本人维护；被教案或课程引用中的教材不能删除</CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            <div className="space-y-2">
              <Label htmlFor="lib-tb-select">选择教材</Label>
              <select
                id="lib-tb-select"
                value={selectedTextbookId}
                onChange={(event) => setSelectedTextbookId(event.target.value)}
                className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
              >
                <option value="">— 未选择 —</option>
                {textbooks.map((book) => (
                  <option key={book.id} value={book.id}>
                    {book.name}（{book.subjectName ?? "学科未定"} · {book.chapterCount} 章节）
                  </option>
                ))}
              </select>
            </div>
            <div className="space-y-2 border-t pt-3">
              <Label>{textbookForm.id ? "编辑教材" : "新建教材"}</Label>
              <select
                value={textbookForm.subjectId}
                onChange={(event) => setTextbookForm((cur) => ({ ...cur, subjectId: event.target.value }))}
                className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                aria-label="教材学科"
              >
                <option value="">— 选择学科 —</option>
                {subjects.map((subject) => (
                  <option key={subject.id} value={subject.id}>{subject.name}</option>
                ))}
              </select>
              <Input
                value={textbookForm.name}
                onChange={(event) => setTextbookForm((cur) => ({ ...cur, name: event.target.value }))}
                placeholder="教材名称，如：义务教育教科书 化学 九年级上册"
              />
              <div className="grid grid-cols-2 gap-2">
                <Input
                  value={textbookForm.edition}
                  onChange={(event) => setTextbookForm((cur) => ({ ...cur, edition: event.target.value }))}
                  placeholder="版本（可选）"
                />
                <Input
                  value={textbookForm.grade}
                  onChange={(event) => setTextbookForm((cur) => ({ ...cur, grade: event.target.value }))}
                  placeholder="年级（可选）"
                />
              </div>
              <div className="flex gap-2">
                <Button
                  disabled={busy !== null || !textbookForm.subjectId || !textbookForm.name.trim()}
                  onClick={() => void run("tb-save", async () => {
                    const saved = await core.textbookUpsert({
                      id: textbookForm.id || undefined,
                      subjectId: textbookForm.subjectId,
                      name: textbookForm.name.trim(),
                      edition: textbookForm.edition.trim() || undefined,
                      grade: textbookForm.grade.trim() || undefined,
                    });
                    setTextbookForm({ id: "", subjectId: "", name: "", edition: "", grade: "" });
                    await refreshTextbooks();
                    setSelectedTextbookId(saved.id);
                  }, "保存教材失败", "教材已保存")}
                >
                  <Save className="h-4 w-4" /> 保存教材
                </Button>
                {selectedTextbookId ? (
                  <>
                    <Button
                      variant="outline"
                      disabled={busy !== null}
                      onClick={() => {
                        const book = textbooks.find((item) => item.id === selectedTextbookId);
                        if (book) {
                          setTextbookForm({
                            id: book.id,
                            subjectId: book.subjectId,
                            name: book.name,
                            edition: book.edition ?? "",
                            grade: book.grade ?? "",
                          });
                        }
                      }}
                    >
                      编辑所选
                    </Button>
                    <Button
                      variant="ghost"
                      disabled={busy !== null}
                      onClick={() => void run("tb-del", async () => {
                        await core.textbookDelete(selectedTextbookId);
                        setSelectedTextbookId("");
                        await refreshTextbooks();
                      }, "删除教材失败（可能已被教案或课程引用）", "教材已删除")}
                    >
                      <Trash2 className="h-4 w-4" /> 删除所选
                    </Button>
                  </>
                ) : null}
              </div>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <BookMarked className="h-4 w-4" /> 章节目录维护
            </CardTitle>
            <CardDescription>增删、改名、上下移、改父级都在库里完成；被引用的章节不能删除</CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            {!selectedTextbookId ? (
              <p className="text-sm text-muted-foreground">先在左侧选择一本教材。</p>
            ) : (
              <>
                <div className="max-h-[380px] space-y-1 overflow-y-auto pr-1">
                  {chapters.length === 0 ? (
                    <p className="text-sm text-muted-foreground">这本教材还没有章节，用下方表单添加或导入目录。</p>
                  ) : (
                    chapters.map((chapter) => (
                      <ChapterRow
                        key={chapter.id}
                        chapter={chapter}
                        chapters={chapters}
                        busy={busy !== null}
                        onMove={(direction) => void run(`ch-move-${chapter.id}`, async () => {
                          await core.chapterMove(chapter.id, selectedTextbookId, direction);
                          await refreshChapters(selectedTextbookId);
                        }, "移动章节失败")}
                        onRename={(title) => void run(`ch-rename-${chapter.id}`, async () => {
                          await core.chapterUpsert({
                            id: chapter.id,
                            textbookId: selectedTextbookId,
                            parentId: chapter.parentId ?? undefined,
                            title,
                          });
                          await refreshChapters(selectedTextbookId);
                        }, "重命名章节失败")}
                        onReparent={(parentId) => void run(`ch-parent-${chapter.id}`, async () => {
                          await core.chapterUpsert({
                            id: chapter.id,
                            textbookId: selectedTextbookId,
                            parentId: parentId || undefined,
                            title: chapter.title,
                          });
                          await refreshChapters(selectedTextbookId);
                        }, "调整父级失败")}
                        onDelete={() => void run(`ch-del-${chapter.id}`, async () => {
                          await core.chapterDelete(chapter.id, selectedTextbookId);
                          await refreshChapters(selectedTextbookId);
                        }, "删除章节失败（可能已被引用或含有子章节）")}
                      />
                    ))
                  )}
                </div>
                <div className="flex gap-2 border-t pt-3">
                  <Input
                    value={chapterForm.title}
                    onChange={(event) => setChapterForm((cur) => ({ ...cur, title: event.target.value }))}
                    placeholder="新章节标题"
                  />
                  <select
                    value={chapterForm.parentId}
                    onChange={(event) => setChapterForm((cur) => ({ ...cur, parentId: event.target.value }))}
                    className="h-10 w-[180px] rounded-lg border border-input bg-background px-2 text-sm"
                    aria-label="父章节"
                  >
                    <option value="">— 顶级 —</option>
                    {chapters.map((chapter) => (
                      <option key={chapter.id} value={chapter.id}>
                        {"　".repeat(chapter.depth)}{chapter.title}
                      </option>
                    ))}
                  </select>
                  <Button
                    disabled={busy !== null || !chapterForm.title.trim()}
                    onClick={() => void run("ch-add", async () => {
                      await core.chapterUpsert({
                        textbookId: selectedTextbookId,
                        parentId: chapterForm.parentId || undefined,
                        title: chapterForm.title.trim(),
                      });
                      setChapterForm({ title: "", parentId: "" });
                      await refreshChapters(selectedTextbookId);
                    }, "添加章节失败")}
                  >
                    <Plus className="h-4 w-4" /> 添加
                  </Button>
                </div>
                <div className="space-y-2 border-t pt-3">
                  <Label htmlFor="lib-import">导入目录：粘贴文本（支持 1.1 编号 / 第X章 第X节 / 缩进层级 / CSV）</Label>
                  <textarea
                    id="lib-import"
                    value={importText}
                    onChange={(event) => setImportText(event.target.value)}
                    rows={5}
                    className="w-full rounded-lg border border-input bg-background px-3 py-2 font-mono text-xs leading-5"
                    placeholder={"第一单元 走进化学世界\n  课题1 物质的变化和性质\n  课题2 化学是一门以实验为基础的科学"}
                  />
                  <div className="flex flex-wrap gap-2">
                    <Button
                      variant="outline"
                      disabled={busy !== null || !importText.trim()}
                      onClick={() => void run("import-preview", async () => {
                        const preview = await core.textbookImportPreview({
                          textbookId: selectedTextbookId,
                          rawText: importText,
                        });
                        setImportRows(preview.rows);
                        setImportWarnings(preview.warnings);
                      }, "解析目录失败")}
                    >
                      解析预览
                    </Button>
                    <Button
                      variant="outline"
                      disabled={busy !== null}
                      onClick={() => void run("import-file", async () => {
                        const selected = await open({
                          multiple: false,
                          directory: false,
                          title: "选择目录文件（txt/csv/md/docx/xlsx）",
                          filters: [{ name: "目录文件", extensions: ["txt", "csv", "md", "docx", "xlsx"] }],
                        });
                        if (typeof selected !== "string" || !selected) return;
                        const preview = await core.textbookImportPreview({
                          textbookId: selectedTextbookId,
                          filePath: selected,
                        });
                        setImportRows(preview.rows);
                        setImportWarnings(preview.warnings);
                      }, "读取目录文件失败")}
                    >
                      <FileUp className="h-4 w-4" /> 从文件导入
                    </Button>
                    {importRows ? (
                      <Button
                        disabled={busy !== null}
                        onClick={() => void run("import-apply", async () => {
                          await core.textbookImportApply(selectedTextbookId, importRows);
                          setImportRows(null);
                          setImportWarnings([]);
                          setImportText("");
                          await refreshChapters(selectedTextbookId);
                          await refreshTextbooks();
                        }, "导入目录失败", `已导入 ${importRows.length} 个章节`)}
                      >
                        确认导入 {importRows.length} 个章节
                      </Button>
                    ) : null}
                  </div>
                  {importWarnings.length ? (
                    <p className="text-xs text-amber-600">{importWarnings.join("；")}</p>
                  ) : null}
                  {importRows ? (
                    <div className="max-h-[220px] overflow-y-auto rounded-lg border border-border px-3 py-2">
                      {importRows.map((row, index) => (
                        <div key={index} className="py-0.5 text-sm" style={{ paddingLeft: `${row.depth * 18}px` }}>
                          {row.title}
                        </div>
                      ))}
                    </div>
                  ) : null}
                </div>
              </>
            )}
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2">
            <History className="h-4 w-4" /> 教案版本
          </CardTitle>
          <CardDescription>查看任一教案的历史版本，并把某个版本恢复为当前版本（课程工作区里的快照不受影响）</CardDescription>
        </CardHeader>
        <CardContent className="space-y-3">
          <select
            value={selectedLessonId}
            onChange={(event) => {
              setSelectedLessonId(event.target.value);
              setViewingVersion(null);
            }}
            className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
            aria-label="选择教案"
          >
            <option value="">— 选择教案 —</option>
            {lessons.map((lesson) => (
              <option key={lesson.id} value={lesson.id}>{lesson.title}</option>
            ))}
          </select>
          {selectedLessonId && versions.length === 0 ? (
            <p className="text-sm text-muted-foreground">这份教案还没有保存过版本。</p>
          ) : null}
          <div className="space-y-2">
            {versions.map((version) => (
              <div key={version.id} className="flex items-center justify-between rounded-lg border border-border px-3 py-2">
                <div className="min-w-0 text-sm">
                  <span className="font-medium">v{version.versionNo}</span>
                  <span className="ml-2 text-muted-foreground">
                    {version.createdAt.slice(0, 16).replace("T", " ")} · {version.source}
                    {version.note ? ` · ${version.note}` : ""}
                  </span>
                  {selectedLesson?.currentVersionId === version.id ? (
                    <Badge variant="secondary" className="ml-2">当前版本</Badge>
                  ) : null}
                </div>
                <div className="flex shrink-0 gap-1.5">
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={busy !== null}
                    onClick={() => void run(`ver-get-${version.id}`, async () => {
                      setViewingVersion(await core.lessonVersionGet(selectedLessonId, version.id));
                    }, "读取版本内容失败")}
                  >
                    查看
                  </Button>
                  {selectedLesson?.currentVersionId !== version.id ? (
                    <Button
                      size="sm"
                      disabled={busy !== null}
                      onClick={() => void run(`ver-set-${version.id}`, async () => {
                        await core.lessonSetCurrentVersion(selectedLessonId, version.id);
                        setLessons(await core.lessonList({}));
                      }, "恢复版本失败", `已把 v${version.versionNo} 恢复为当前版本`)}
                    >
                      恢复为当前版本
                    </Button>
                  ) : null}
                </div>
              </div>
            ))}
          </div>
          {viewingVersion ? (
            <div className="space-y-1">
              <Label>版本 v{viewingVersion.versionNo} 内容</Label>
              <pre className="max-h-[300px] overflow-auto whitespace-pre-wrap rounded-lg bg-secondary/50 p-3 font-mono text-xs leading-5">
                {JSON.stringify(viewingVersion.content, null, 2)}
              </pre>
            </div>
          ) : null}
          {busy ? (
            <p className="flex items-center gap-2 text-xs text-muted-foreground">
              <LoaderCircle className="h-3.5 w-3.5 animate-spin" /> 处理中…
            </p>
          ) : null}
        </CardContent>
      </Card>
    </div>
  );
}

function ChapterRow({
  chapter,
  chapters,
  busy,
  onMove,
  onRename,
  onReparent,
  onDelete,
}: {
  chapter: Chapter;
  chapters: Chapter[];
  busy: boolean;
  onMove: (direction: "up" | "down") => void;
  onRename: (title: string) => void;
  onReparent: (parentId: string) => void;
  onDelete: () => void;
}) {
  const [editing, setEditing] = useState(false);
  const [title, setTitle] = useState(chapter.title);
  return (
    <div
      className="flex items-center gap-1.5 rounded-lg border border-border px-2.5 py-1.5"
      style={{ marginLeft: `${chapter.depth * 18}px` }}
    >
      {editing ? (
        <>
          <Input value={title} onChange={(event) => setTitle(event.target.value)} className="h-8" />
          <Button
            size="sm"
            disabled={busy || !title.trim()}
            onClick={() => {
              onRename(title.trim());
              setEditing(false);
            }}
          >
            保存
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setEditing(false)}>
            取消
          </Button>
        </>
      ) : (
        <>
          <span className="min-w-0 flex-1 truncate text-sm">
            {chapter.title}
            {chapter.lessonCount > 0 ? (
              <span className="ml-2 text-xs text-muted-foreground">{chapter.lessonCount} 份教案</span>
            ) : null}
          </span>
          <select
            value={chapter.parentId ?? ""}
            onChange={(event) => onReparent(event.target.value)}
            disabled={busy}
            className="h-8 w-[130px] rounded-md border border-input bg-background px-1 text-xs"
            aria-label="父章节"
          >
            <option value="">顶级</option>
            {chapters
              .filter((item) => item.id !== chapter.id)
              .map((item) => (
                <option key={item.id} value={item.id}>
                  {"　".repeat(item.depth)}{item.title}
                </option>
              ))}
          </select>
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => onMove("up")} aria-label="上移">
            <ArrowUp className="h-3.5 w-3.5" />
          </Button>
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => onMove("down")} aria-label="下移">
            <ArrowDown className="h-3.5 w-3.5" />
          </Button>
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => setEditing(true)}>
            改名
          </Button>
          <Button size="sm" variant="ghost" disabled={busy} onClick={onDelete} aria-label="删除章节">
            <Trash2 className="h-3.5 w-3.5" />
          </Button>
        </>
      )}
    </div>
  );
}

function errorText(cause: unknown, fallback: string): string {
  return cause instanceof CoreCommandError ? `[${cause.code}] ${cause.message}` : fallback;
}
