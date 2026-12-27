import { useCallback, useEffect, useState } from "react";
import { ArrowLeft, BookOpenCheck, History, Link2, Save } from "lucide-react";
import { core } from "@/lib/commands";
import type { Lesson, LessonVersion, Material, Session } from "@/types/contracts";
import { Badge, Button, Card, ErrorBar, Label, OkBar, Select, Textarea, errText } from "@/components/ui";

/** 课程工作区：一节课的教案（版本快照）、资料、课前/课中/课后、上次遗留与历史 */
export function CourseWorkspace({ session, teacherId, onBack }: { session: Session; teacherId?: string; onBack: () => void }) {
  const [s, setS] = useState<Session>(session);
  const [lessons, setLessons] = useState<Lesson[]>([]);
  const [snapshot, setSnapshot] = useState<LessonVersion | null>(null);
  const [materials, setMaterials] = useState<Material[]>([]);
  const [allMaterials, setAllMaterials] = useState<Material[]>([]);
  const [previous, setPrevious] = useState<Session | null>(null);
  const [history, setHistory] = useState<Session[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [ok, setOk] = useState<string | null>(null);

  const [prepNote, setPrepNote] = useState(session.prepNote ?? "");
  const [taught, setTaught] = useState(session.taughtContent ?? "");
  const [unfinished, setUnfinished] = useState(session.unfinished ?? "");
  const [reflection, setReflection] = useState(session.reflection ?? "");
  const [nextAdj, setNextAdj] = useState(session.nextAdjustments ?? "");
  const [observation, setObservation] = useState(session.observation ?? "");
  const [homework, setHomework] = useState(session.homework ?? "");
  const [linkLessonId, setLinkLessonId] = useState("");
  const [linkMaterialId, setLinkMaterialId] = useState("");
  const [followTitle, setFollowTitle] = useState("");

  const load = useCallback(async () => {
    try {
      const fresh = await core.sessionGet(session.id);
      setS(fresh);
      setLessons(await core.lessonList());
      setAllMaterials(await core.materialList());
      setMaterials(await core.sessionMaterials(session.id));
      setPrevious(await core.sessionPrevious(session.id));
      setHistory(await core.classSubjectHistory(fresh.classId, fresh.subjectId ?? undefined, 10));
      if (fresh.lessonVersionId) {
        setSnapshot(await core.lessonVersionGet(fresh.lessonVersionId));
      } else {
        setSnapshot(null);
      }
    } catch (e) { setError(errText(e, "加载课程工作区失败")); }
  }, [session.id]);

  useEffect(() => { void load(); }, [load]);

  async function doLinkLesson() {
    if (!linkLessonId) return;
    try {
      setS(await core.sessionLinkLesson(s.id, linkLessonId));
      setOk("教案已关联，并已锁定当前版本快照");
      await load();
    } catch (e) { setError(errText(e, "关联教案失败")); }
  }

  async function doPrep(status: string) {
    try {
      setS(await core.sessionSetPrep(s.id, status, prepNote || undefined));
      setOk(status === "prepared" ? "已标记准备完成" : "准备情况已保存");
    } catch (e) { setError(errText(e, "保存准备情况失败")); }
  }

  async function doSaveRecord(markTaught: boolean) {
    try {
      setS(await core.sessionSaveRecord(s.id, {
        taughtContent: taught || undefined,
        unfinished: unfinished || undefined,
        reflection: reflection || undefined,
        nextAdjustments: nextAdj || undefined,
        observation: observation || undefined,
        homework: homework || undefined,
        markTaught,
      }));
      setOk(markTaught ? "课堂记录已保存，本节课已完成" : "记录已保存");
      await load();
    } catch (e) { setError(errText(e, "保存记录失败")); }
  }

  async function doLinkMaterial() {
    if (!linkMaterialId) return;
    try {
      await core.sessionLinkMaterial(s.id, linkMaterialId);
      setOk("资料已关联到本节课");
      await load();
    } catch (e) { setError(errText(e, "关联资料失败")); }
  }

  async function doFollowTask() {
    if (!followTitle.trim()) return;
    try {
      await core.taskCreate(teacherId, "teaching", followTitle.trim(), undefined, "manual", s.id, s.lessonId ?? undefined, undefined, 0);
      setFollowTitle("");
      setOk("后续任务已创建，可在今日工作台查看");
    } catch (e) { setError(errText(e, "创建任务失败")); }
  }

  const sections: { title: string; body: string }[] = snapshot ? safeParse(snapshot.contentJson) : [];

  return (
    <div className="space-y-4">
      <div className="flex items-center gap-3">
        <Button variant="ghost" onClick={onBack}><ArrowLeft className="h-4 w-4" />返回</Button>
        <div>
          <div className="text-base font-semibold">{s.date} · {s.startTime}-{s.endTime} · {s.subjectName ?? "课程"} · {s.className ?? ""}{s.room ? ` · ${s.room}` : ""}</div>
          <div className="text-xs text-muted">课程工作区 · 第{s.periodNo}节</div>
        </div>
        <div className="ml-auto flex gap-2">
          {s.status === "cancelled" ? <Badge tone="warn">停课</Badge> : s.status === "taught" ? <Badge tone="gray">已完成</Badge> : s.prepStatus === "prepared" ? <Badge tone="green">已准备</Badge> : <Badge>待准备</Badge>}
        </div>
      </div>
      <ErrorBar message={error} />
      <OkBar message={ok} />

      {previous && (previous.unfinished || previous.nextAdjustments || previous.reflection) && (
        <Card className="border-pine/40 bg-pine-light/40 p-4">
          <div className="mb-1 flex items-center gap-2 text-sm font-semibold text-pine-dark"><History className="h-4 w-4" />上次课程遗留（{previous.date}，来自上次课后记录）</div>
          {previous.unfinished && <div className="text-sm">未完成：{previous.unfinished}</div>}
          {previous.nextAdjustments && <div className="text-sm">下次调整：{previous.nextAdjustments}</div>}
          {previous.reflection && <div className="text-sm text-muted">上次反思：{previous.reflection}</div>}
        </Card>
      )}

      <div className="grid gap-4 lg:grid-cols-2">
        {/* 教案与版本快照 */}
        <Card className="p-4">
          <div className="mb-2 flex items-center gap-2 font-semibold"><BookOpenCheck className="h-4 w-4 text-pine" />教案</div>
          {s.lessonId ? (
            <>
              <div className="text-sm font-medium">{s.lessonTitle}</div>
              <div className="mb-2 text-xs text-muted">本节课使用的是关联时锁定的版本快照{snapshot ? `（V${snapshot.versionNo}）` : ""}，教案后续改版不会影响这节课的记录。</div>
              <div className="space-y-2">
                {sections.map((sec, i) => (
                  <div key={i} className="rounded-md bg-paper px-3 py-2">
                    <div className="text-xs font-semibold text-pine-dark">{sec.title}</div>
                    <div className="whitespace-pre-wrap text-sm">{sec.body}</div>
                  </div>
                ))}
                {sections.length === 0 && <p className="text-sm text-muted">（教案内容为空）</p>}
              </div>
            </>
          ) : (
            <>
              <p className="mb-2 text-sm text-warn">尚未关联教案</p>
              <div className="flex gap-2">
                <Select value={linkLessonId} onChange={(e) => setLinkLessonId(e.target.value)} className="flex-1">
                  <option value="">选择已有教案</option>
                  {lessons.map((l) => <option key={l.id} value={l.id}>{l.title}（V{l.currentVersionNo}）</option>)}
                </Select>
                <Button onClick={doLinkLesson}><Link2 className="h-4 w-4" />关联</Button>
              </div>
              <p className="mt-2 text-xs text-muted">没有合适的教案时，去「教材教案库」新建一份再回来关联。</p>
            </>
          )}
          <div className="mt-4 border-t border-line pt-3">
            <Label>关联教学资料（课件、实验材料等，可多份）</Label>
            <div className="flex gap-2">
              <Select value={linkMaterialId} onChange={(e) => setLinkMaterialId(e.target.value)} className="flex-1">
                <option value="">选择资料</option>
                {allMaterials.map((m) => <option key={m.id} value={m.id}>{m.title}</option>)}
              </Select>
              <Button variant="ghost" onClick={doLinkMaterial}>关联资料</Button>
            </div>
            <div className="mt-2 space-y-1">
              {materials.map((m) => <div key={m.id} className="rounded-md bg-paper px-2 py-1 text-sm">{m.title}</div>)}
            </div>
          </div>
        </Card>

        {/* 三阶段记录 */}
        <div className="space-y-4">
          <Card className="p-4">
            <div className="mb-2 font-semibold">课前准备</div>
            <Label>准备情况说明（实验材料、课件、预习等）</Label>
            <Textarea rows={2} value={prepNote} onChange={(e) => setPrepNote(e.target.value)} placeholder="如 实验器材已领、课件已拷到教室电脑" />
            <div className="mt-2 flex gap-2">
              <Button variant="ghost" onClick={() => doPrep("preparing")}>标记准备中</Button>
              <Button onClick={() => doPrep("prepared")}>标记准备完成</Button>
            </div>
          </Card>
          <Card className="p-4">
            <div className="mb-2 font-semibold">课堂教学</div>
            <Label>课堂观察（快速记录，可后补）</Label>
            <Textarea rows={2} value={observation} onChange={(e) => setObservation(e.target.value)} placeholder="如 后排两位同学对微观粒子概念有疑问" />
            <Label>实际教学进度 / 讲授内容</Label>
            <Textarea rows={2} value={taught} onChange={(e) => setTaught(e.target.value)} placeholder="本节实际讲了什么" />
            <div className="mt-2 text-right"><Button variant="ghost" onClick={() => doSaveRecord(false)}><Save className="h-4 w-4" />保存课堂记录</Button></div>
          </Card>
          <Card className="p-4">
            <div className="mb-2 font-semibold">课后整理</div>
            <Label>未完成内容（会带到下一次课）</Label>
            <Textarea rows={2} value={unfinished} onChange={(e) => setUnfinished(e.target.value)} />
            <Label>教学反思（不强制，可简写）</Label>
            <Textarea rows={2} value={reflection} onChange={(e) => setReflection(e.target.value)} />
            <Label>下一次课需要调整</Label>
            <Textarea rows={2} value={nextAdj} onChange={(e) => setNextAdj(e.target.value)} />
            <Label>关联作业</Label>
            <Textarea rows={1} value={homework} onChange={(e) => setHomework(e.target.value)} placeholder="如 课后习题 1-4" />
            <div className="mt-2 flex items-center gap-2">
              <input className="min-w-0 flex-1 rounded-md border border-line bg-white px-2.5 py-1.5 text-sm" placeholder="由本节课创建后续任务，如 批改今天的练习" value={followTitle} onChange={(e) => setFollowTitle(e.target.value)} />
              <Button variant="ghost" onClick={doFollowTask}>建任务</Button>
              <Button onClick={() => doSaveRecord(true)}>保存并完成本节课</Button>
            </div>
          </Card>
        </div>
      </div>

      {/* 历史教学记录 */}
      <Card className="p-4">
        <div className="mb-2 flex items-center gap-2 font-semibold"><History className="h-4 w-4 text-pine" />本班本科历史教学记录</div>
        {history.length === 0 && <p className="text-sm text-muted">暂无历史记录。</p>}
        <div className="space-y-1.5">
          {history.map((h) => (
            <div key={h.id} className="rounded-md border border-line bg-white px-3 py-2 text-sm">
              <span className="font-medium">{h.date}</span>
              <span className="text-muted"> · {h.lessonTitle ?? "未关联教案"}</span>
              {h.taughtContent && <div className="text-muted">讲授：{h.taughtContent}</div>}
              {h.unfinished && <div className="text-warn">遗留：{h.unfinished}</div>}
            </div>
          ))}
        </div>
      </Card>
    </div>
  );
}

function safeParse(json: string): { title: string; body: string }[] {
  try {
    const v = JSON.parse(json);
    if (Array.isArray(v)) return v.map((x) => ({ title: String(x.title ?? ""), body: String(x.body ?? "") }));
  } catch { /* 忽略坏数据 */ }
  return [];
}
