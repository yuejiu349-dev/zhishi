import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  BookOpen,
  BookPlus,
  ChevronRight,
  FolderTree,
  History,
  LoaderCircle,
  Plus,
  Save,
  Trash2,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ConfirmDialog, Modal, Notice, RiskCancelled, asErrorText, useRiskConfirm } from "@/components/ui/modal";
import { core } from "@/lib/commands";
import { formatYmd, formatTime } from "@/lib/dates";
import { useCoreData } from "@/lib/use-core-data";
import type {
  ChapterNode,
  Lesson,
  LessonPlanContent,
  LessonVersion,
  LessonWorkflow,
  Textbook,
  WorkflowHistory,
} from "@/types/contracts";

const STAGE_LABEL: Record<string, string> = { pre: "课前", during: "课中", post: "课后" };

type TextbookDraft = { id: string | null; name: string; edition: string; grade: string; subjectId: string };
const EMPTY_TEXTBOOK: TextbookDraft = { id: null, name: "", edition: "", grade: "", subjectId: "" };

type FlatNode = { node: ChapterNode; depth: number };

function flatten(nodes: ChapterNode[], depth = 0): FlatNode[] {
  return nodes.flatMap((node) => [{ node, depth }, ...flatten(node.children, depth + 1)]);
}

/** 把任意版本的 content 规整成编辑器用的结构；老格式里没有的字段留空，不丢未知字段。 */
function toPlan(content: Record<string, unknown>): LessonPlanContent {
  const text = (key: string) => {
    const value = content[key];
    if (typeof value === "string") return value;
    if (Array.isArray(value)) return value.map((item) => (typeof item === "string" ? item : JSON.stringify(item))).join("\n");
    return "";
  };
  const stages = Array.isArray(content.stages)
    ? content.stages.flatMap((item) => {
        if (typeof item === "string") return [{ title: "", detail: item, minutes: "" }];
        if (item && typeof item === "object") {
          const record = item as Record<string, unknown>;
          return [{
            title: String(record.title ?? record.name ?? record.step ?? ""),
            detail: String(record.detail ?? record.content ?? record.description ?? ""),
            minutes: String(record.minutes ?? record.duration ?? ""),
          }];
        }
        return [];
      })
    : [];
  return {
    ...content,
    objectives: text("objectives"),
    keyPoints: text("keyPoints"),
    preparation: text("preparation"),
    activities: text("activities"),
    stages,
    blackboard: text("blackboard"),
    homework: text("homework"),
  };
}

export function LibraryPage({ onOpenLesson }: { onOpenLesson: (occurrenceId: string) => void }) {
  const base = useCoreData();
  const [textbooks, setTextbooks] = useState<Textbook[]>([]);
  const [textbookId, setTextbookId] = useState("");
  const [tree, setTree] = useState<ChapterNode[]>([]);
  const [chapterId, setChapterId] = useState("");
  const [lessons, setLessons] = useState<Lesson[]>([]);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [textbookDraft, setTextbookDraft] = useState<TextbookDraft | null>(null);
  const [deletingTextbook, setDeletingTextbook] = useState<Textbook | null>(null);
  const [deletingChapter, setDeletingChapter] = useState<ChapterNode | null>(null);
  const [renaming, setRenaming] = useState<ChapterNode | null>(null);
  const [renameText, setRenameText] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  // 教材 / 章节下面还有内容或被教案关联时，本地核心先给风险说明，教师确认后才真正删除。
  const riskGuard = useRiskConfirm();

  const loadTextbooks = useCallback(async () => {
    const rows = await core.textbookList({ includeArchived: true });
    setTextbooks(rows);
    return rows;
  }, []);

  useEffect(() => {
    void loadTextbooks()
      .then((rows) => { if (rows[0]) setTextbookId((current) => current || rows[0].id); })
      .catch((cause) => setError(asErrorText(cause, "教材列表读取失败")));
  }, [loadTextbooks]);

  useEffect(() => {
    if (!textbookId) { setTree([]); return; }
    void core.chapterTree({ textbookId, includeArchived: true }).then(setTree).catch((cause) => setError(asErrorText(cause, "章节读取失败")));
  }, [textbookId]);

  const loadLessons = useCallback(async () => {
    const rows = await core.lessonList({ textbookId: textbookId || undefined, chapterId: chapterId || undefined });
    setLessons(rows);
  }, [textbookId, chapterId]);

  useEffect(() => {
    void loadLessons().catch((cause) => setError(asErrorText(cause, "教案列表读取失败")));
  }, [loadLessons]);

  async function run(key: string, action: () => Promise<void>, done?: string) {
    setBusy(key);
    setError(null);
    setMessage(null);
    try {
      await action();
      if (done) setMessage(done);
    } catch (cause) {
      if (cause instanceof RiskCancelled) return;
      setError(asErrorText(cause, "操作失败"));
    } finally {
      setBusy(null);
    }
  }

  const textbook = textbooks.find((item) => item.id === textbookId) ?? null;
  const flatTree = useMemo(() => flatten(tree), [tree]);
  const selectedChapter = flatTree.find((item) => item.node.id === chapterId)?.node ?? null;

  function saveTextbook() {
    if (!textbookDraft) return;
    const name = textbookDraft.name.trim();
    if (!name || !textbookDraft.subjectId) {
      setError("教材需要名称和学科");
      return;
    }
    void run("textbook", async () => {
      const saved = await core.textbookUpsert({
        id: textbookDraft.id ?? undefined,
        subjectId: textbookDraft.subjectId,
        name,
        edition: textbookDraft.edition.trim() || undefined,
        grade: textbookDraft.grade.trim() || undefined,
      });
      setTextbookDraft(null);
      await loadTextbooks();
      setTextbookId(saved.id);
    }, "教材已保存");
  }

  function toggleArchive() {
    if (!textbook) return;
    void run("archive", async () => {
      await core.textbookArchive(textbook.id, !textbook.isArchived);
      await loadTextbooks();
    }, textbook.isArchived ? "教材已重新启用" : "教材已停用（已有教案不受影响）");
  }

  function addChapter(parent: ChapterNode | null) {
    const title = window.prompt(parent ? `在「${parent.title}」下新建章节 / 课时的名称` : "新建章节 / 课时的名称");
    if (!title?.trim()) return;
    void run("chapter", async () => {
      await core.chapterUpsert({ textbookId: textbook!.id, parentId: parent?.id, title: title.trim() });
      setTree(await core.chapterTree({ textbookId: textbook!.id, includeArchived: true }));
    }, parent ? "已添加子章节 / 课时" : "已添加章节");
  }

  function saveRename() {
    if (!renaming || !renameText.trim()) return;
    void run("rename", async () => {
      await core.chapterUpsert({ id: renaming.id, title: renameText.trim() });
      setRenaming(null);
      setTree(await core.chapterTree({ textbookId, includeArchived: true }));
    }, "已重命名");
  }

  function createLesson() {
    setCreating(true);
  }

  const editing = creating ? null : lessons.find((item) => item.id === editingId) ?? null;

  return (
    <div className="animate-enter mx-auto max-w-[1400px] px-7 py-8">
      <section className="flex flex-wrap items-end justify-between gap-6">
        <div>
          <h1 className="text-[28px] font-semibold tracking-tight">教材与教案</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            教材 → 章节 → 课时（叶子章节），教案挂在课时下，可以反复修改并保留每个版本；同一份教案可以排给多节课。
          </p>
        </div>
        <Button type="button" onClick={() => setTextbookDraft(EMPTY_TEXTBOOK)}>
          <BookPlus className="h-4 w-4" /> 新建教材
        </Button>
      </section>

      <Notice error={error} message={message} />

      {!base.teacher ? (
        <p className="mt-6 text-sm text-muted-foreground">先到「教师与班级」建立教师身份，才能创建教材和教案。</p>
      ) : null}

      <div className="mt-6 grid grid-cols-1 gap-5 lg:grid-cols-[300px_minmax(0,1fr)_minmax(0,1.2fr)]">
        {/* 教材 */}
        <aside className="rounded-xl border bg-card">
          <div className="flex items-center gap-2 border-b px-4 py-3 text-sm font-semibold"><BookOpen className="h-4 w-4" /> 教材</div>
          <div className="max-h-[70vh] overflow-y-auto p-2">
            {textbooks.length === 0 ? <p className="px-2 py-4 text-xs text-muted-foreground">还没有教材，点右上角新建。</p> : null}
            {textbooks.map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => { setTextbookId(item.id); setChapterId(""); }}
                className={`mb-1 w-full rounded-lg px-3 py-2 text-left ${item.id === textbookId ? "bg-primary text-primary-foreground" : "hover:bg-secondary"}`}
              >
                <div className="truncate text-sm font-medium">{item.name}</div>
                <div className="truncate text-xs opacity-80">
                  {item.subjectName}{item.edition ? ` · ${item.edition}` : ""}{item.grade ? ` · ${item.grade}` : ""}
                  {item.isArchived ? " · 已停用" : ""}
                </div>
              </button>
            ))}
          </div>
          {textbook ? (
            <div className="flex flex-wrap gap-2 border-t p-3">
              <Button type="button" size="sm" variant="outline" onClick={() => setTextbookDraft({ id: textbook.id, name: textbook.name, edition: textbook.edition ?? "", grade: textbook.grade ?? "", subjectId: textbook.subjectId })} disabled={textbook.isArchived}>编辑</Button>
              <Button type="button" size="sm" variant="outline" onClick={() => void toggleArchive()}>{textbook.isArchived ? "启用" : "停用"}</Button>
              <Button type="button" size="sm" variant="ghost" onClick={() => setDeletingTextbook(textbook)}><Trash2 className="h-3.5 w-3.5" /> 删除</Button>
            </div>
          ) : null}
        </aside>

        {/* 章节 / 课时 */}
        <aside className="rounded-xl border bg-card">
          <div className="flex items-center justify-between border-b px-4 py-3">
            <span className="flex items-center gap-2 text-sm font-semibold"><FolderTree className="h-4 w-4" /> 章节与课时</span>
            <Button type="button" size="sm" variant="outline" onClick={() => addChapter(null)} disabled={!textbook || textbook.isArchived}>
              <Plus className="h-3.5 w-3.5" /> 新建
            </Button>
          </div>
          <div className="max-h-[62vh] overflow-y-auto p-2">
            {tree.length === 0 ? <p className="px-2 py-4 text-xs text-muted-foreground">{textbook ? "还没有章节。先建单元，再在单元下建课时。" : "先在左侧选一本教材。"}</p> : null}
            {flatTree.map(({ node, depth }) => (
              <div key={node.id} className={`group flex items-center rounded-lg pr-1 ${node.id === chapterId ? "bg-primary/10" : "hover:bg-secondary"}`} style={{ paddingLeft: `${8 + depth * 16}px` }}>
                <button type="button" className="min-w-0 flex-1 py-2 text-left" onClick={() => setChapterId(node.id === chapterId ? "" : node.id)}>
                  <div className="truncate text-sm">{node.title}</div>
                  <div className="text-[11px] text-muted-foreground">
                    {node.isPeriod ? "课时" : "单元"} · {node.lessonCount} 份教案
                  </div>
                </button>
                <div className="hidden shrink-0 gap-0.5 group-hover:flex">
                  <Button type="button" size="sm" variant="ghost" className="h-7 px-1.5 text-[11px]" onClick={() => addChapter(node)} title="在下面新建子章节 / 课时"><Plus className="h-3 w-3" /></Button>
                  <Button type="button" size="sm" variant="ghost" className="h-7 px-1.5 text-[11px]" onClick={() => { setRenaming(node); setRenameText(node.title); }} title="重命名">改名</Button>
                  <Button type="button" size="sm" variant="ghost" className="h-7 px-1.5 text-[11px]" onClick={() => setDeletingChapter(node)} title="删除"><Trash2 className="h-3 w-3" /></Button>
                </div>
              </div>
            ))}
          </div>
        </aside>

        {/* 教案 */}
        <section className="rounded-xl border bg-card">
          <div className="flex items-center justify-between border-b px-4 py-3">
            <span className="flex items-center gap-2 text-sm font-semibold">
              教案
              {selectedChapter ? <span className="text-xs font-normal text-muted-foreground">· {selectedChapter.title}</span> : textbook ? <span className="text-xs font-normal text-muted-foreground">· {textbook.name}（全部）</span> : null}
            </span>
            <Button type="button" size="sm" onClick={createLesson} disabled={!textbook || textbook.isArchived}>
              <Plus className="h-3.5 w-3.5" /> 新建教案
            </Button>
          </div>
          <div className="max-h-[62vh] overflow-y-auto p-2">
            {creating ? (
              <LessonEditor
                key="new"
                textbook={textbook}
                chapter={selectedChapter}
                onClose={() => setCreating(false)}
                onSaved={async () => { setCreating(false); await loadLessons(); }}
              />
            ) : null}
            {lessons.length === 0 && !creating ? <p className="px-2 py-4 text-xs text-muted-foreground">这里还没有教案。</p> : null}
            {lessons.map((item) => (
              <div key={item.id} className={`mb-1 rounded-lg px-3 py-2 ${item.id === editingId ? "bg-secondary" : "hover:bg-secondary/60"}`}>
                <button type="button" className="w-full text-left" onClick={() => setEditingId(item.id === editingId ? null : item.id)}>
                  <div className="flex items-center gap-2">
                    <span className="truncate text-sm font-medium">{item.title}</span>
                    <Badge variant="outline">{item.status === "draft" ? "草稿" : item.status === "ready" ? "已就绪" : item.status === "taught" ? "已上过" : "已归档"}</Badge>
                  </div>
                  <div className="text-[11px] text-muted-foreground">
                    {base.subjectName(item.subjectId)} · {item.versionCount} 个版本 · 更新于 {formatTime(item.updatedAt)}
                  </div>
                </button>
              </div>
            ))}
          </div>
        </section>
      </div>

      {editing ? (
        <LessonEditor
          key={editing.id}
          lesson={editing}
          onClose={() => setEditingId(null)}
          onSaved={async () => { await loadLessons(); }}
          onDeleted={() => { setEditingId(null); void loadLessons(); void loadTextbooks(); }}
          onOpenLesson={onOpenLesson}
        />
      ) : null}

      {textbookDraft ? (
        <Modal
          title={textbookDraft.id ? "编辑教材" : "新建教材"}
          onClose={() => setTextbookDraft(null)}
          footer={
            <>
              <Button type="button" variant="outline" onClick={() => setTextbookDraft(null)}>取消</Button>
              <Button type="button" onClick={() => saveTextbook()} disabled={busy !== null}>{busy === "textbook" ? "保存中…" : "保存"}</Button>
            </>
          }
        >
          <div className="grid grid-cols-2 gap-3">
            <Field label="教材名称" className="col-span-2"><Input value={textbookDraft.name} onChange={(event) => setTextbookDraft({ ...textbookDraft, name: event.target.value })} placeholder="例：九年级化学 上册" /></Field>
            <Field label="学科">
              <select value={textbookDraft.subjectId} onChange={(event) => setTextbookDraft({ ...textbookDraft, subjectId: event.target.value })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
                <option value="">选择学科</option>
                {base.subjects.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
              </select>
            </Field>
            <Field label="版本"><Input value={textbookDraft.edition} onChange={(event) => setTextbookDraft({ ...textbookDraft, edition: event.target.value })} placeholder="例：人教版" /></Field>
            <Field label="年级"><Input value={textbookDraft.grade} onChange={(event) => setTextbookDraft({ ...textbookDraft, grade: event.target.value })} placeholder="例：初三" /></Field>
          </div>
        </Modal>
      ) : null}

      {renaming ? (
        <Modal title="重命名" size="sm" onClose={() => setRenaming(null)} footer={
          <>
            <Button type="button" variant="outline" onClick={() => setRenaming(null)}>取消</Button>
            <Button type="button" onClick={() => saveRename()} disabled={busy !== null || !renameText.trim()}>保存</Button>
          </>
        }>
          <Input value={renameText} onChange={(event) => setRenameText(event.target.value)} />
        </Modal>
      ) : null}

      <ConfirmDialog
        open={deletingTextbook !== null}
        title="删除教材？"
        message={deletingTextbook ? <>删除《{deletingTextbook.name}》。如果它下面还有章节或仍被教案使用，会先告诉你具体影响，由你决定是否继续。</> : null}
        confirmLabel="删除" destructive busy={busy === "delete-textbook"}
        onConfirm={() => { const target = deletingTextbook; if (!target) return; void run("delete-textbook", async () => { await riskGuard.withRisk((force) => core.textbookDelete(target.id, force)); setDeletingTextbook(null); await loadTextbooks(); }, "教材已删除"); }}
        onCancel={() => setDeletingTextbook(null)}
      />
      <ConfirmDialog
        open={deletingChapter !== null}
        title="删除章节 / 课时？"
        message={deletingChapter ? <>删除「{deletingChapter.title}」。如果下面还有子章节或已经挂了教案，会先告诉你具体影响，由你决定是否继续。</> : null}
        confirmLabel="删除" destructive busy={busy === "delete-chapter"}
        onConfirm={() => { const target = deletingChapter; if (!target) return; void run("delete-chapter", async () => { await riskGuard.withRisk((force) => core.chapterDelete(target.id, force)); setDeletingChapter(null); setTree(await core.chapterTree({ textbookId, includeArchived: true })); }, "已删除"); }}
        onCancel={() => setDeletingChapter(null)}
      />
      {riskGuard.dialog}
    </div>
  );
}

function Field({ label, children, className = "" }: { label: string; children: ReactNode; className?: string }) {
  return (
    <div className={`space-y-1 ${className}`}>
      <Label>{label}</Label>
      {children}
    </div>
  );
}

type PlanDraft = {
  title: string;
  subjectId: string;
  chapterId: string;
  objectives: string;
  keyPoints: string;
  preparation: string;
  activities: string;
  stages: { title: string; detail: string; minutes: string }[];
  blackboard: string;
  homework: string;
};

function emptyPlan(subjectId = "", chapterId = ""): PlanDraft {
  return { title: "", subjectId, chapterId, objectives: "", keyPoints: "", preparation: "", activities: "", stages: [], blackboard: "", homework: "" };
}

function planContent(draft: PlanDraft): Record<string, unknown> {
  return {
    objectives: draft.objectives,
    keyPoints: draft.keyPoints,
    preparation: draft.preparation,
    activities: draft.activities,
    stages: draft.stages.filter((stage) => stage.title.trim() || stage.detail.trim()),
    blackboard: draft.blackboard,
    homework: draft.homework,
  };
}

function LessonEditor({
  lesson,
  textbook,
  chapter,
  onClose,
  onSaved,
  onDeleted,
  onOpenLesson,
}: {
  lesson?: Lesson;
  textbook?: Textbook | null;
  chapter?: ChapterNode | null;
  onClose: () => void;
  onSaved: () => Promise<void>;
  onDeleted?: () => void;
  onOpenLesson?: (occurrenceId: string) => void;
}) {
  const base = useCoreData();
  const isNew = !lesson;
  const [draft, setDraft] = useState<PlanDraft>(() =>
    lesson
      ? { ...emptyPlan(lesson.subjectId, lesson.chapterId ?? ""), title: lesson.title }
      : emptyPlan(textbook?.subjectId ?? "", chapter?.id ?? ""),
  );
  const [versions, setVersions] = useState<LessonVersion[]>([]);
  const [activeVersionId, setActiveVersionId] = useState<string | null>(null);
  const [history, setHistory] = useState<WorkflowHistory[]>([]);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const riskGuard = useRiskConfirm();

  const applyContent = useCallback((content: Record<string, unknown>) => {
    const plan = toPlan(content);
    setDraft((current) => ({
      ...current,
      objectives: plan.objectives ?? "",
      keyPoints: plan.keyPoints ?? "",
      preparation: plan.preparation ?? "",
      activities: plan.activities ?? "",
      stages: (plan.stages ?? []).map((stage) => ({ title: stage.title ?? "", detail: stage.detail ?? "", minutes: stage.minutes ?? "" })),
      blackboard: plan.blackboard ?? "",
      homework: plan.homework ?? "",
    }));
  }, []);

  useEffect(() => {
    if (!lesson) return;
    void (async () => {
      try {
        const [list, recorded] = await Promise.all([
          core.lessonVersionList(lesson.id),
          core.workflowLessonHistory(lesson.id, 30).catch(() => [] as WorkflowHistory[]),
        ]);
        setVersions(list);
        setHistory(recorded);
        const currentId = lesson.currentVersionId ?? list[0]?.id;
        if (currentId) {
          const current = await core.lessonVersionGet(lesson.id, currentId);
          setActiveVersionId(current.id);
          applyContent(current.content);
        }
      } catch (cause) {
        setError(asErrorText(cause, "教案内容读取失败"));
      }
    })();
  }, [lesson, applyContent]);

  const patch = (value: Partial<PlanDraft>) => setDraft((current) => ({ ...current, ...value }));
  const patchStage = (index: number, value: Partial<PlanDraft["stages"][number]>) =>
    setDraft((current) => ({ ...current, stages: current.stages.map((item, at) => (at === index ? { ...item, ...value } : item)) }));

  async function save() {
    const title = draft.title.trim();
    if (!title) { setError("教案需要标题"); return; }
    if (!draft.subjectId) { setError("请选择学科"); return; }
    setBusy("save");
    setError(null);
    setMessage(null);
    try {
      if (isNew) {
        const created = await core.lessonCreate({ title, subjectId: draft.subjectId, textbookId: textbook?.id, chapterId: draft.chapterId || undefined, visibility: "private" });
        await core.lessonSaveVersion({ lessonId: created.id, title, content: planContent(draft) });
      } else {
        await core.lessonSaveVersion({ lessonId: lesson.id, title, content: planContent(draft), parentVersionId: activeVersionId ?? undefined });
      }
      setMessage(isNew ? "教案已创建" : "已保存为新版本，旧版本保留");
      await onSaved();
      if (lesson) setVersions(await core.lessonVersionList(lesson.id));
    } catch (cause) {
      setError(asErrorText(cause, "保存失败"));
    } finally {
      setBusy(null);
    }
  }

  async function loadVersion(version: LessonVersion) {
    setBusy(`version-${version.id}`);
    try {
      const full = await core.lessonVersionGet(lesson!.id, version.id);
      setActiveVersionId(full.id);
      applyContent(full.content);
      setDraft((current) => ({ ...current, title: full.title ?? current.title }));
      setMessage(`正在查看第 ${full.versionNo} 版；在此基础上保存会生成新版本，不会覆盖它`);
    } catch (cause) {
      setError(asErrorText(cause, "版本读取失败"));
    } finally {
      setBusy(null);
    }
  }

  async function setCurrent(version: LessonVersion) {
    setBusy(`current-${version.id}`);
    try {
      await core.lessonSetCurrentVersion(lesson!.id, version.id);
      setMessage(`第 ${version.versionNo} 版已设为当前版本`);
      await onSaved();
    } catch (cause) {
      setError(asErrorText(cause, "设置失败"));
    } finally {
      setBusy(null);
    }
  }

  async function remove() {
    setBusy("delete");
    try {
      await riskGuard.withRisk((force) => core.lessonDelete(lesson!.id, force));
      setConfirmDelete(false);
      onDeleted?.();
    } catch (cause) {
      if (!(cause instanceof RiskCancelled)) setError(asErrorText(cause, "删除失败"));
      setConfirmDelete(false);
    } finally {
      setBusy(null);
    }
  }

  const textarea = "min-h-[84px] w-full rounded-lg border border-input bg-background px-3 py-2 text-sm leading-6";

  return (
    <>
      <Modal
        title={isNew ? "新建教案" : `编辑教案：${lesson?.title}`}
        description="每次保存都会生成一个新版本，旧版本不会被覆盖；已经上过的课引用的是当时的版本，改教案不影响历史授课记录。"
        size="lg"
        onClose={onClose}
        footer={
          <>
            {!isNew ? <Button type="button" variant="destructive" onClick={() => setConfirmDelete(true)} disabled={busy !== null}><Trash2 className="h-4 w-4" /> 删除教案</Button> : null}
            <Button type="button" variant="outline" onClick={onClose}>关闭</Button>
            <Button type="button" onClick={() => void save()} disabled={busy !== null}>
              {busy === "save" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Save className="h-4 w-4" />}
              {isNew ? "创建教案" : "保存为新版本"}
            </Button>
          </>
        }
      >
        <Notice error={error} message={message} />
        <div className="grid grid-cols-2 gap-3">
          <Field label="教案标题" className="col-span-2"><Input value={draft.title} onChange={(event) => patch({ title: event.target.value })} placeholder="例：氧气的性质" /></Field>
          <Field label="学科">
            <select value={draft.subjectId} onChange={(event) => patch({ subjectId: event.target.value })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
              <option value="">选择学科</option>
              {base.subjects.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
            </select>
          </Field>
          <Field label="所属教材 / 课时">
            <Input value={textbook?.name ?? "（未关联教材）"} readOnly className="bg-secondary/40" />
          </Field>
          <Field label="教学目标"><textarea className={textarea} value={draft.objectives} onChange={(event) => patch({ objectives: event.target.value })} placeholder="这节课结束后学生应能做什么" /></Field>
          <Field label="教学重点与难点"><textarea className={textarea} value={draft.keyPoints} onChange={(event) => patch({ keyPoints: event.target.value })} /></Field>
          <Field label="课前准备"><textarea className={textarea} value={draft.preparation} onChange={(event) => patch({ preparation: event.target.value })} placeholder="器材、课件、分组等" /></Field>
          <Field label="课堂活动"><textarea className={textarea} value={draft.activities} onChange={(event) => patch({ activities: event.target.value })} placeholder="实验、讨论、练习等" /></Field>
          <div className="col-span-2 space-y-1">
            <Label>教学过程</Label>
            {draft.stages.length === 0 ? <p className="text-xs text-muted-foreground">还没有环节，点下面添加。</p> : null}
            {draft.stages.map((stage, index) => (
              <div key={index} className="grid grid-cols-[160px_72px_minmax(0,1fr)_32px] gap-2">
                <Input value={stage.title} onChange={(event) => patchStage(index, { title: event.target.value })} placeholder="环节，例：导入" />
                <Input value={stage.minutes} onChange={(event) => patchStage(index, { minutes: event.target.value })} placeholder="分钟" />
                <Input value={stage.detail} onChange={(event) => patchStage(index, { detail: event.target.value })} placeholder="这一环节做什么" />
                <Button type="button" size="icon" variant="ghost" onClick={() => setDraft((current) => ({ ...current, stages: current.stages.filter((_, at) => at !== index) }))} aria-label="删除这个环节"><Trash2 className="h-3.5 w-3.5" /></Button>
              </div>
            ))}
            <Button type="button" size="sm" variant="outline" onClick={() => setDraft((current) => ({ ...current, stages: [...current.stages, { title: "", detail: "", minutes: "" }] }))}>
              <Plus className="h-3.5 w-3.5" /> 添加环节
            </Button>
          </div>
          <Field label="板书设计"><textarea className={textarea} value={draft.blackboard} onChange={(event) => patch({ blackboard: event.target.value })} /></Field>
          <Field label="课后作业"><textarea className={textarea} value={draft.homework} onChange={(event) => patch({ homework: event.target.value })} /></Field>
        </div>

        {!isNew ? (
          <div className="mt-6 grid grid-cols-2 gap-5 border-t pt-4">
            <div>
              <h3 className="mb-2 text-sm font-semibold">版本记录</h3>
              {versions.length === 0 ? <p className="text-xs text-muted-foreground">还没有保存过内容。</p> : null}
              <div className="space-y-1">
                {versions.map((version) => (
                  <div key={version.id} className={`flex items-center gap-2 rounded-md border px-3 py-1.5 text-xs ${version.id === activeVersionId ? "border-primary bg-primary/5" : "border-border/70"}`}>
                    <span>第 {version.versionNo} 版</span>
                    <span className="text-muted-foreground">{formatTime(version.createdAt)}</span>
                    <span className="text-muted-foreground">{version.source === "ai_draft" || version.source === "ai_edited" ? "AI 参与" : "手写"}</span>
                    <Button type="button" size="sm" variant="ghost" className="ml-auto h-7" onClick={() => void loadVersion(version)} disabled={busy !== null}>查看</Button>
                    <Button type="button" size="sm" variant="ghost" className="h-7" onClick={() => void setCurrent(version)} disabled={busy !== null || version.id === lesson?.currentVersionId}>
                      {version.id === lesson?.currentVersionId ? "当前版本" : "设为当前"}
                    </Button>
                  </div>
                ))}
              </div>
            </div>
            <div>
              <h3 className="mb-2 flex items-center gap-2 text-sm font-semibold"><History className="h-4 w-4" /> 历次授课记录</h3>
              {history.length === 0 ? (
                <p className="text-xs leading-5 text-muted-foreground">这份教案还没有实际上课的记录。排进课表、在课程工作区写了课前/课中/课后内容后，会出现在这里，下次再用这份教案时可以参考。</p>
              ) : null}
              <div className="space-y-1.5">
                {history.map((item) => (
                  <div key={item.id} className="rounded-md border border-border/70 px-3 py-2 text-xs">
                    <div className="flex flex-wrap gap-2">
                      <span className="font-medium">{formatYmd(item.occurrenceDate)}</span>
                      <span className="text-muted-foreground">第 {item.slot} 节 · {item.className ?? "不指定班级"}</span>
                      <Badge variant="outline">{STAGE_LABEL[item.stage] ?? item.stage}</Badge>
                      <span className="text-muted-foreground">第 {item.workflowVersion} 次保存</span>
                    </div>
                    <p className="mt-1 whitespace-pre-wrap leading-5 text-muted-foreground">{summarize(item.content)}</p>
                    {onOpenLesson ? (
                      <Button type="button" size="sm" variant="ghost" className="mt-1 h-7 px-2 text-[11px]" onClick={() => onOpenLesson(item.occurrenceId)}>
                        打开这节课的工作区 <ChevronRight className="h-3 w-3" />
                      </Button>
                    ) : null}
                  </div>
                ))}
              </div>
            </div>
          </div>
        ) : null}
      </Modal>

      <ConfirmDialog
        open={confirmDelete}
        title="删除这份教案？"
        message="教案会从列表里移除，历史授课记录保留。如果还有没上过的课排着这份教案，会先告诉你具体影响，由你决定是否继续。"
        confirmLabel="删除" destructive busy={busy === "delete"}
        onConfirm={() => void remove()} onCancel={() => setConfirmDelete(false)}
      />
      {riskGuard.dialog}
    </>
  );
}

type WorkflowLike = Pick<LessonWorkflow, "content">;

function summarize(content: WorkflowLike["content"]): string {
  const parts: string[] = [];
  const walk = (value: unknown) => {
    if (typeof value === "string") {
      if (value.trim()) parts.push(value.trim());
      return;
    }
    if (Array.isArray(value)) { value.forEach(walk); return; }
    if (value && typeof value === "object") Object.values(value as Record<string, unknown>).forEach(walk);
  };
  Object.values(content).forEach(walk);
  return parts.join("；").slice(0, 200);
}
