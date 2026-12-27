import { useCallback, useEffect, useState } from "react";
import { BookOpen, FolderTree, History, Plus, RotateCcw, Upload } from "lucide-react";
import { core } from "@/lib/commands";
import type { Chapter, Lesson, LessonSection, LessonVersion, Subject, Textbook } from "@/types/contracts";
import { Badge, Button, Card, ErrorBar, Input, Label, Modal, OkBar, Select, Textarea, errText } from "@/components/ui";

/** 教材教案库：教师自己维护教材目录与教案版本 */
export function LibraryPage({ teacherId }: { teacherId?: string }) {
  const [textbooks, setTextbooks] = useState<Textbook[]>([]);
  const [subjects, setSubjects] = useState<Subject[]>([]);
  const [tbId, setTbId] = useState("");
  const [chapters, setChapters] = useState<Chapter[]>([]);
  const [lessons, setLessons] = useState<Lesson[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [ok, setOk] = useState<string | null>(null);

  const [tbName, setTbName] = useState("");
  const [tbEdition, setTbEdition] = useState("");
  const [tbGrade, setTbGrade] = useState("");
  const [tbSubject, setTbSubject] = useState("");

  const [chTitle, setChTitle] = useState("");
  const [chParent, setChParent] = useState("");

  const [importOpen, setImportOpen] = useState(false);
  const [importText, setImportText] = useState("");
  const [preview, setPreview] = useState<{ depth: number; title: string }[] | null>(null);

  const [lessonModal, setLessonModal] = useState(false);
  const [editLesson, setEditLesson] = useState<Lesson | null>(null);
  const [lTitle, setLTitle] = useState("");
  const [lChapter, setLChapter] = useState("");
  const [lSections, setLSections] = useState<LessonSection[]>([{ title: "教学目标", body: "" }, { title: "教学过程", body: "" }, { title: "板书与作业", body: "" }]);
  const [versions, setVersions] = useState<LessonVersion[]>([]);
  const [versionModal, setVersionModal] = useState<Lesson | null>(null);
  const [viewVersion, setViewVersion] = useState<LessonVersion | null>(null);

  const load = useCallback(async () => {
    try {
      setTextbooks(await core.textbookList());
      setSubjects(await core.subjectList());
      setLessons(await core.lessonList());
      if (tbId) setChapters(await core.chapterList(tbId));
    } catch (e) { setError(errText(e, "加载教案库失败")); }
  }, [tbId]);

  useEffect(() => { void load(); }, [load]);

  async function createTextbook() {
    if (!tbName.trim()) { setError("先填教材名称"); return; }
    try {
      const tb = await core.textbookCreate(tbName.trim(), tbSubject || undefined, tbEdition || undefined, tbGrade || undefined);
      setTbName(""); setTbId(tb.id);
      setOk("教材已创建，接下来可添加章节或导入目录");
      await load();
    } catch (e) { setError(errText(e, "创建教材失败")); }
  }

  async function addChapter() {
    if (!tbId || !chTitle.trim()) return;
    try {
      await core.chapterCreate(tbId, chParent || undefined, chTitle.trim());
      setChTitle("");
      await load();
    } catch (e) { setError(errText(e, "添加章节失败")); }
  }

  async function doParse() {
    try {
      setPreview(await core.catalogParse(importText));
    } catch (e) { setError(errText(e, "解析目录失败")); }
  }

  async function doApplyImport() {
    if (!preview || !tbId) return;
    try {
      await core.catalogApply(tbId, preview);
      setImportOpen(false);
      setPreview(null);
      setOk(`目录已导入（${preview.length} 条），导入前已由你预览确认`);
      await load();
    } catch (e) { setError(errText(e, "导入目录失败")); }
  }

  function openLessonEditor(lesson?: Lesson) {
    if (lesson) {
      setEditLesson(lesson);
      setLTitle(lesson.title);
      setLChapter(lesson.chapterId ?? "");
      void (async () => {
        const vs = await core.lessonVersions(lesson.id);
        const cur = vs.find((v) => v.id === lesson.currentVersionId) ?? vs[vs.length - 1];
        if (cur) {
          try {
            const secs = JSON.parse(cur.contentJson);
            if (Array.isArray(secs) && secs.length) setLSections(secs);
          } catch { /* 保持默认 */ }
        }
      })();
    } else {
      setEditLesson(null);
      setLTitle("");
      setLChapter("");
      setLSections([{ title: "教学目标", body: "" }, { title: "教学过程", body: "" }, { title: "板书与作业", body: "" }]);
    }
    setLessonModal(true);
  }

  async function saveLesson() {
    if (!lTitle.trim()) { setError("教案标题不能为空"); return; }
    const contentJson = JSON.stringify(lSections.filter((s) => s.title.trim() || s.body.trim()));
    try {
      if (editLesson) {
        await core.lessonUpdate(editLesson.id, lTitle.trim(), contentJson, "编辑保存");
        setOk("已保存为新版本，历史版本保留");
      } else {
        const tb = tbId || undefined;
        await core.lessonCreate(teacherId, lTitle.trim(), undefined, tb, lChapter || undefined, undefined, contentJson);
        setOk("教案已创建（V1）");
      }
      setLessonModal(false);
      await load();
    } catch (e) { setError(errText(e, "保存教案失败")); }
  }

  async function openVersions(lesson: Lesson) {
    try {
      setVersions(await core.lessonVersions(lesson.id));
      setVersionModal(lesson);
    } catch (e) { setError(errText(e, "读取版本失败")); }
  }

  const chapterName = (id: string | null) => chapters.find((c) => c.id === id)?.title ?? lessons.find((l) => l.chapterId === id)?.chapterId ?? "";

  return (
    <div className="space-y-4">
      <ErrorBar message={error} />
      <OkBar message={ok} />
      <div className="grid gap-4 lg:grid-cols-5">
        {/* 教材与目录 */}
        <Card className="p-4 lg:col-span-2">
          <div className="mb-3 flex items-center gap-2 font-semibold"><FolderTree className="h-4 w-4 text-pine" />教材与目录</div>
          <div className="mb-3 grid grid-cols-2 gap-2">
            <Input placeholder="教材名称，如 九年级化学上册" value={tbName} onChange={(e) => setTbName(e.target.value)} className="col-span-2" />
            <Input placeholder="版本，如 人教版" value={tbEdition} onChange={(e) => setTbEdition(e.target.value)} />
            <Input placeholder="年级" value={tbGrade} onChange={(e) => setTbGrade(e.target.value)} />
            <Select value={tbSubject} onChange={(e) => setTbSubject(e.target.value)} className="col-span-2 w-full">
              <option value="">学科（可空）</option>
              {subjects.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
            </Select>
            <Button onClick={createTextbook} className="col-span-2"><Plus className="h-4 w-4" />新建教材</Button>
          </div>
          <Label>选择教材</Label>
          <Select value={tbId} onChange={(e) => setTbId(e.target.value)} className="w-full">
            <option value="">请选择教材</option>
            {textbooks.map((t) => <option key={t.id} value={t.id}>{t.name}{t.edition ? `（${t.edition}）` : ""}</option>)}
          </Select>
          {tbId && (
            <>
              <div className="mt-3 space-y-1">
                {chapters.map((c) => (
                  <div key={c.id} className="flex items-center gap-2 rounded-md bg-paper px-2 py-1.5 text-sm" style={{ marginLeft: c.parentId ? 18 : 0 }}>
                    <span className="min-w-0 flex-1">{c.title}</span>
                    <button className="text-xs text-muted hover:text-ink" onClick={async () => { await core.chapterUpdate(c.id, undefined, undefined, c.seq + 1); await load(); }}>下移</button>
                    <button className="text-xs text-muted hover:text-ink" onClick={async () => { await core.chapterUpdate(c.id, undefined, undefined, Math.max(0, c.seq - 1)); await load(); }}>上移</button>
                    <button className="text-xs text-warn hover:underline" onClick={async () => {
                      try { await core.chapterDelete(c.id); await load(); } catch (e) { setError(errText(e, "删除章节失败")); }
                    }}>删除</button>
                  </div>
                ))}
                {chapters.length === 0 && <p className="text-sm text-muted">还没有章节，可手动添加或导入已有目录。</p>}
              </div>
              <div className="mt-3 grid grid-cols-2 gap-2">
                <Input placeholder="新章节/课时标题" value={chTitle} onChange={(e) => setChTitle(e.target.value)} className="col-span-2" />
                <Select value={chParent} onChange={(e) => setChParent(e.target.value)} className="w-full">
                  <option value="">作为一级章节</option>
                  {chapters.filter((c) => !c.parentId).map((c) => <option key={c.id} value={c.id}>挂到「{c.title}」下</option>)}
                </Select>
                <Button variant="ghost" onClick={addChapter}>添加章节</Button>
                <Button variant="ghost" onClick={() => { setImportOpen(true); setPreview(null); }} className="col-span-2"><Upload className="h-4 w-4" />导入已有目录（粘贴文本）</Button>
              </div>
            </>
          )}
        </Card>

        {/* 教案列表 */}
        <Card className="p-4 lg:col-span-3">
          <div className="mb-3 flex items-center justify-between">
            <span className="flex items-center gap-2 font-semibold"><BookOpen className="h-4 w-4 text-pine" />教案库</span>
            <Button onClick={() => openLessonEditor()}><Plus className="h-4 w-4" />新建教案</Button>
          </div>
          {lessons.length === 0 && <p className="text-sm text-muted">还没有教案。教案是你长期维护的教学成果，排课时关联即可复用，不必每次重写。</p>}
          <div className="space-y-2">
            {lessons.map((l) => (
              <div key={l.id} className="flex items-center gap-3 rounded-lg border border-line bg-white px-3 py-2.5">
                <div className="min-w-0 flex-1">
                  <div className="truncate text-sm font-medium">{l.title}</div>
                  <div className="text-xs text-muted">{l.chapterId ? `章节：${chapterName(l.chapterId)}` : "未挂章节"} · 一份教案可被多节课、多个班级复用</div>
                </div>
                <Badge tone="green">V{l.currentVersionNo}</Badge>
                <button className="text-xs text-pine hover:underline" onClick={() => openLessonEditor(l)}>编辑（存新版本）</button>
                <button className="flex items-center gap-1 text-xs text-pine hover:underline" onClick={() => openVersions(l)}><History className="h-3.5 w-3.5" />版本</button>
                <button className="text-xs text-warn hover:underline" onClick={async () => {
                  try { await core.lessonDelete(l.id); await load(); } catch (e) { setError(errText(e, "删除教案失败")); }
                }}>删除</button>
              </div>
            ))}
          </div>
        </Card>
      </div>

      {/* 目录导入 */}
      <Modal open={importOpen} title="导入教材目录（先预览，确认后才写入）" onClose={() => setImportOpen(false)}>
        <p className="mb-2 text-sm text-muted">把 Word / Excel 里的目录文字粘贴到下面（一行一条，子级用行首空格缩进，或用 1.1 这类编号）。AI 识别的结果也粘到这里，确认无误再导入，不会覆盖已有目录。</p>
        <Textarea rows={9} value={importText} onChange={(e) => setImportText(e.target.value)} placeholder={"第三单元 物质构成的奥秘\n  课题1 分子和原子\n  课题2 原子的结构"} />
        <div className="mt-2 text-right"><Button variant="ghost" onClick={doParse}>解析预览</Button></div>
        {preview && (
          <>
            <div className="mt-2 max-h-48 space-y-1 overflow-y-auto rounded-md bg-paper p-2">
              {preview.map((l, i) => <div key={i} className="text-sm" style={{ marginLeft: l.depth * 18 }}>{l.title}</div>)}
            </div>
            <div className="mt-3 flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setPreview(null)}>再改改</Button>
              <Button onClick={doApplyImport}>确认导入 {preview.length} 条</Button>
            </div>
          </>
        )}
      </Modal>

      {/* 教案编辑 */}
      <Modal open={lessonModal} title={editLesson ? `编辑教案（保存为 V${editLesson.currentVersionNo + 1}）` : "新建教案"} onClose={() => setLessonModal(false)}>
        <Label>标题</Label>
        <Input value={lTitle} onChange={(e) => setLTitle(e.target.value)} placeholder="如 分子和原子第一课时教案" />
        <Label>所属章节（在左侧选好教材后可选）</Label>
        <Select value={lChapter} onChange={(e) => setLChapter(e.target.value)} className="w-full">
          <option value="">不挂章节</option>
          {chapters.map((c) => <option key={c.id} value={c.id}>{c.title}</option>)}
        </Select>
        <div className="mt-3 space-y-3">
          {lSections.map((sec, i) => (
            <div key={i} className="rounded-md border border-line p-2">
              <Input value={sec.title} onChange={(e) => { const v = [...lSections]; v[i] = { ...v[i], title: e.target.value }; setLSections(v); }} placeholder="环节名称（可按你的习惯改）" />
              <Textarea rows={3} value={sec.body} onChange={(e) => { const v = [...lSections]; v[i] = { ...v[i], body: e.target.value }; setLSections(v); }} placeholder="内容" className="mt-2" />
            </div>
          ))}
          <Button variant="ghost" onClick={() => setLSections([...lSections, { title: "", body: "" }])}><Plus className="h-4 w-4" />增加一个环节</Button>
        </div>
        <p className="mt-2 text-xs text-muted">模板只是起点：环节名称和数量都可按你的习惯增减，不强制统一格式。</p>
        <div className="mt-3 flex justify-end gap-2">
          <Button variant="ghost" onClick={() => setLessonModal(false)}>取消</Button>
          <Button onClick={saveLesson}>保存教案</Button>
        </div>
      </Modal>

      {/* 版本列表 */}
      <Modal open={!!versionModal} title={`版本历史 · ${versionModal?.title ?? ""}`} onClose={() => setVersionModal(null)}>
        <div className="space-y-2">
          {versions.map((v) => (
            <div key={v.id} className="flex items-center gap-2 rounded-md border border-line bg-white px-3 py-2 text-sm">
              <Badge tone={versionModal?.currentVersionId === v.id ? "green" : "gray"}>V{v.versionNo}</Badge>
              <span className="min-w-0 flex-1 truncate">{v.title}{v.note ? ` · ${v.note}` : ""}（{v.source}）</span>
              <button className="text-xs text-pine hover:underline" onClick={() => setViewVersion(v)}>查看</button>
              {versionModal?.currentVersionId !== v.id && (
                <button className="flex items-center gap-1 text-xs text-pine hover:underline" onClick={async () => {
                  if (!versionModal) return;
                  try {
                    await core.lessonRestore(versionModal.id, v.id);
                    setOk(`已恢复 V${v.versionNo} 为新版本`);
                    setVersionModal(null);
                    await load();
                  } catch (e) { setError(errText(e, "恢复版本失败")); }
                }}><RotateCcw className="h-3.5 w-3.5" />恢复为新版本</button>
              )}
            </div>
          ))}
        </div>
        {viewVersion && (
          <div className="mt-3 rounded-md bg-paper p-3">
            <div className="mb-1 text-sm font-semibold">V{viewVersion.versionNo} 内容</div>
            <pre className="whitespace-pre-wrap text-xs">{viewVersion.contentJson}</pre>
          </div>
        )}
      </Modal>
    </div>
  );
}
