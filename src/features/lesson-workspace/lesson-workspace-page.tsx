import { useCallback, useEffect, useMemo, useState } from "react";
import { ArrowLeft, BookOpen, ClipboardCheck, History, LoaderCircle, MessageSquareText, Save, Sparkles } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Notice, asErrorText } from "@/components/ui/modal";
import { useAiAssist } from "@/features/ai/ai-assist";
import { core } from "@/lib/commands";
import { addDays, formatYmd, todayYmd } from "@/lib/dates";
import type { Lesson, LessonWorkflow, ScheduleOccurrence, WorkflowHistory, WorkflowStage } from "@/types/contracts";

type Tab = "plan" | "pre" | "during" | "post" | "history";

/** 每个阶段记录哪些字段：课前是计划，课中/课后是实际发生的事。 */
const STAGE_FIELDS: Record<WorkflowStage, { key: string; label: string; placeholder: string }[]> = {
  pre: [
    { key: "goals", label: "本节课要达成什么", placeholder: "例：能说出氧气检验的方法并独立操作" },
    { key: "prep", label: "课前准备", placeholder: "例：氧气瓶 6 只、集气瓶、火柴" },
    { key: "plan", label: "这节课打算怎么上", placeholder: "按环节写；具体教案在「教材与教案」里" },
  ],
  during: [
    { key: "notes", label: "课堂实际情况", placeholder: "例：分组实验用时偏长，第 3 组没有完成" },
    { key: "questions", label: "学生提出的问题", placeholder: "例：为什么铁丝要在火柴快熄灭时伸入" },
    { key: "timing", label: "时间把控", placeholder: "例：导入 8 分钟，超时 3 分钟" },
  ],
  post: [
    { key: "reflection", label: "课后反思", placeholder: "哪里顺、哪里卡" },
    { key: "leftover", label: "没讲完 / 留到下次的内容", placeholder: "例：铁丝燃烧实验留到下节课演示" },
    { key: "improvement", label: "下次怎么改", placeholder: "例：提前分好器材，实验限时 12 分钟" },
  ],
};

const STAGE_LABEL: Record<WorkflowStage, string> = { pre: "课前计划", during: "课中记录", post: "课后整理" };

type LessonWorkspaceProps = {
  occurrenceId: string;
  onBack: () => void;
  onGoLibrary: () => void;
  onGoSchedule: () => void;
  onGoAiSettings: () => void;
};

export function LessonWorkspacePage({ occurrenceId, onBack, onGoLibrary, onGoSchedule, onGoAiSettings }: LessonWorkspaceProps) {
  const ai = useAiAssist();
  const [course, setCourse] = useState<ScheduleOccurrence | null | undefined>(undefined);
  const [workflows, setWorkflows] = useState<LessonWorkflow[]>([]);
  const [previous, setPrevious] = useState<LessonWorkflow | null>(null);
  const [lessons, setLessons] = useState<Lesson[]>([]);
  const [planText, setPlanText] = useState<Record<string, string>>({});
  const [history, setHistory] = useState<WorkflowHistory[]>([]);
  const [tab, setTab] = useState<Tab>("plan");
  const [drafts, setDrafts] = useState<Record<WorkflowStage, Record<string, string>>>({ pre: {}, during: {}, post: {} });
  const [dirty, setDirty] = useState<Partial<Record<WorkflowStage, boolean>>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const load = useCallback(async () => {
    const today = todayYmd();
    const rows = await core.scheduleList({ fromDate: addDays(today, -150), toDate: addDays(today, 200), includeCancelled: true, onlyMyClasses: false });
    const found = rows.find((item) => item.id === occurrenceId) ?? null;
    setCourse(found);
    if (!found) return;
    const [records, last, allLessons] = await Promise.all([
      core.workflowList(found.id),
      core.workflowPrevious(found.id).catch(() => null),
      core.lessonList({}),
    ]);
    setWorkflows(records);
    setPrevious(last);
    setLessons(allLessons);
    setDrafts({ pre: latest(records, "pre"), during: latest(records, "during"), post: latest(records, "post") });
    setDirty({});
    if (found.lessonId) {
      const lesson = allLessons.find((item) => item.id === found.lessonId) ?? null;
      if (lesson?.currentVersionId) {
        const version = await core.lessonVersionGet(lesson.id, lesson.currentVersionId);
        setPlanText(planToText(version.content));
      } else {
        setPlanText(lesson ? { 标题: lesson.title } : {});
      }
      setHistory((await core.workflowLessonHistory(found.lessonId, 60)).filter((item) => item.occurrenceId !== found.id));
    } else {
      setPlanText({});
      setHistory([]);
    }
  }, [occurrenceId]);

  useEffect(() => {
    void load().catch((cause) => setError(asErrorText(cause, "课程工作区读取失败")));
  }, [load]);

  /** 每个阶段取最新一次保存的内容；老版本留在历史里。 */
  function latest(records: LessonWorkflow[], stage: WorkflowStage): Record<string, string> {
    const newest = records.filter((item) => item.stage === stage).sort((a, b) => b.workflowVersion - a.workflowVersion)[0];
    return newest ? recordToText(newest.content) : {};
  }

  const versions = useMemo(() => {
    const count: Record<WorkflowStage, number> = { pre: 0, during: 0, post: 0 };
    for (const item of workflows) count[item.stage] = Math.max(count[item.stage], item.workflowVersion);
    return count;
  }, [workflows]);

  const lesson = course?.lessonId ? lessons.find((item) => item.id === course.lessonId) ?? null : null;
  const subjectLessons = useMemo(() => lessons.filter((item) => !course?.subjectId || item.subjectId === course.subjectId), [lessons, course?.subjectId]);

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

  function saveStage(stage: WorkflowStage) {
    if (!course) return;
    const content = Object.fromEntries(
      Object.entries(drafts[stage]).filter(([, value]) => typeof value === "string" && value.trim()),
    );
    if (Object.keys(content).length === 0) {
      setError("先写点内容再保存");
      return;
    }
    void run(`save-${stage}`, async () => {
      await core.workflowSave({ occurrenceId: course.id, lessonId: course.lessonId ?? undefined, stage, content });
    }, stage === "post" ? "课后整理已保存，这节课记为已完成" : `${STAGE_LABEL[stage]}已保存（第 ${versions[stage] + 1} 次）`);
  }

  function linkLesson(lessonId: string) {
    if (!course) return;
    void run("link", async () => {
      await core.scheduleUpsert({
        id: course.id,
        semesterId: course.semesterId,
        occurrenceDate: course.occurrenceDate,
        slot: course.slot,
        classId: course.classId ?? undefined,
        subjectId: course.subjectId ?? undefined,
        lessonId: lessonId || undefined,
        startTime: course.startTime ?? undefined,
        endTime: course.endTime ?? undefined,
        room: course.room ?? undefined,
        notes: course.notes ?? undefined,
      });
    }, lessonId ? "已关联教案" : "已解除教案关联");
  }

  function textOf(stage: WorkflowStage): string {
    return STAGE_FIELDS[stage].map((field) => `${field.label}：${drafts[stage][field.key] ?? ""}`).join("\n");
  }

  if (course === undefined) {
    return <p className="px-7 py-8 text-sm text-muted-foreground">正在读取这节课…</p>;
  }
  if (course === null) {
    return (
      <div className="px-7 py-8">
        <Notice error="找不到这节课，可能已被删除。" message={null} />
        <Button type="button" variant="outline" onClick={onGoSchedule}>回到课程表</Button>
      </div>
    );
  }

  return (
    <div className="animate-enter mx-auto max-w-[1240px] px-7 py-8">
      <section className="flex flex-wrap items-start justify-between gap-6">
        <div>
          <Button type="button" variant="ghost" size="sm" className="-ml-2 mb-2" onClick={onBack}>
            <ArrowLeft className="h-4 w-4" /> 返回首页
          </Button>
          <h1 className="text-[28px] font-semibold tracking-tight">
            {course.subjectName ?? "课程"} {course.className ? `· ${course.className}` : ""}
          </h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            {formatYmd(course.occurrenceDate)} · 第 {course.slot} 节 {course.startTime ? `${course.startTime}–${course.endTime ?? ""}` : ""}
            {course.room ? ` · ${course.room}` : ""} · {course.status === "done" ? "已完成" : course.status === "cancelled" ? "已停课" : "待上"}
          </p>
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <span className="text-sm text-muted-foreground">教案：</span>
            <select
              value={course.lessonId ?? ""}
              onChange={(event) => linkLesson(event.target.value)}
              disabled={busy !== null}
              className="h-9 rounded-lg border border-input bg-background px-3 text-sm"
              aria-label="关联教案"
            >
              <option value="">未关联教案</option>
              {subjectLessons.map((item) => (
                <option key={item.id} value={item.id}>{item.title}</option>
              ))}
            </select>
            <Button type="button" size="sm" variant="outline" onClick={onGoLibrary}><BookOpen className="h-3.5 w-3.5" /> 到教材与教案编辑</Button>
          </div>
        </div>
        <Badge variant={course.status === "done" ? "outline" : "secondary"}>
          {course.status === "done" ? "已完成" : "课前计划与实际记录分开保存"}
        </Badge>
      </section>

      <Notice error={error} message={message} />

      {previous && versions.post === 0 ? (
        <div className="mt-5 rounded-lg border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm leading-6 text-amber-800">
          <b>上次课后留下的事项：</b>{firstText(previous.content)}
        </div>
      ) : null}

      <div className="mt-5 flex flex-wrap gap-1 border-b">
        {(
          [
            ["plan", "教案（计划）"],
            ["pre", `课前 ${versions.pre ? `· ${versions.pre} 版` : ""}`],
            ["during", `课中 ${versions.during ? `· ${versions.during} 版` : ""}`],
            ["post", `课后 ${versions.post ? `· ${versions.post} 版` : ""}`],
            ["history", `历次授课 ${history.length ? `· ${history.length} 条` : ""}`],
          ] as [Tab, string][]
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            onClick={() => setTab(id)}
            className={`-mb-px rounded-t-lg border border-b-0 px-4 py-2 text-sm ${tab === id ? "border-border bg-card font-medium" : "border-transparent text-muted-foreground hover:text-foreground"}`}
          >
            {label}
            {id !== "plan" && id !== "history" && dirty[id] ? <span className="ml-1 text-destructive">●</span> : null}
          </button>
        ))}
      </div>

      <div className="mt-5">
        {tab === "plan" ? <PlanTab text={planText} onGoLibrary={onGoLibrary} /> : null}
        {tab === "pre" || tab === "during" || tab === "post" ? (
          <StageTab
            stage={tab}
            fields={STAGE_FIELDS[tab]}
            value={drafts[tab]}
            busy={busy}
            onChange={(key, value) => {
              setDrafts((current) => ({ ...current, [tab]: { ...current[tab], [key]: value } }));
              setDirty((current) => ({ ...current, [tab]: true }));
            }}
            onSave={() => saveStage(tab)}
            onAi={async () => {
              const content = await ai.ask(aiRequest(tab, course, lesson, textOf(tab)));
              void content;
            }}
          />
        ) : null}
        {tab === "history" ? <HistoryTab history={history} /> : null}
      </div>

      {ai.reply ? (
        <Card className="mt-5 border-primary/30">
          <CardContent className="py-4">
            <div className="flex items-center justify-between">
              <h3 className="flex items-center gap-2 text-sm font-semibold"><Sparkles className="h-4 w-4" /> AI 回复（只是建议，不会自动写进任何记录）</h3>
              <Button type="button" size="sm" variant="ghost" onClick={ai.clearReply}>收起</Button>
            </div>
            <p className="mt-2 whitespace-pre-wrap text-sm leading-6">{ai.reply}</p>
          </CardContent>
        </Card>
      ) : null}
      {ai.error ? <Notice error={ai.error} message={null} /> : null}
      {ai.dialog}
      <p className="mt-6 text-[11px] leading-4 text-muted-foreground">
        AI 不是使用前提：不配置也能完整备课和记录。所有发往 AI 的内容都会先给你看一遍再发。
        <Button type="button" size="sm" variant="ghost" className="ml-1 h-6 px-2 text-[11px]" onClick={onGoAiSettings}>AI 设置</Button>
      </p>
    </div>
  );
}

function aiRequest(stage: WorkflowStage, course: ScheduleOccurrence, lesson: Lesson | null, text: string) {
  const base = `我是一名${course.subjectName ?? ""}老师，${course.className ? `给${course.className}` : ""}上《${lesson?.title ?? course.subjectName ?? "这节课"}》。\n\n`;
  if (stage === "pre") {
    return {
      purpose: "prep_assist",
      title: "请 AI 帮我完善课前计划？",
      why: "把你写的课前计划发给 AI，让它补充遗漏的准备事项。内容只有教学安排。",
      involvesStudents: false,
      messages: [
        { role: "system" as const, content: "你是一位经验丰富的教研员。根据老师的课前计划，指出可能遗漏的准备事项，并给出不超过 5 条具体建议。用简体中文，分点输出。" },
        { role: "user" as const, content: `${base}我的课前计划：\n${text}` },
      ],
    };
  }
  if (stage === "during") {
    return {
      purpose: "class_notes_tidy",
      title: "请 AI 整理课堂记录？",
      why: "把你记的课堂情况整理成条理清楚的记录，方便课后回看。",
      involvesStudents: true,
      messages: [
        { role: "system" as const, content: "你是一位帮助老师整理课堂记录的助手。把下面的原始记录整理成「课堂情况 / 学生问题 / 时间安排」三部分，不添加记录里没有的事实，不评价学生。用简体中文。" },
        { role: "user" as const, content: `${base}原始记录：\n${text}` },
      ],
    };
  }
  return {
    purpose: "reflection_assist",
    title: "请 AI 协助写课后反思？",
    why: "根据你的课堂记录和已写的反思给出改进建议，供你参考后自己定稿。",
    involvesStudents: true,
    messages: [
      { role: "system" as const, content: "你是一位教研员。根据老师的课堂记录与初步反思，给出 3 条具体可执行的改进建议，不添加记录里没有的事实。用简体中文，分点输出。" },
      { role: "user" as const, content: `${base}课后整理：\n${text}` },
    ],
  };
}

function PlanTab({ text, onGoLibrary }: { text: Record<string, string>; onGoLibrary: () => void }) {
  const labels: Record<string, string> = {
    objectives: "教学目标", keyPoints: "教学重点与难点", preparation: "课前准备", activities: "课堂活动", stages: "教学过程", blackboard: "板书设计", homework: "课后作业", 标题: "标题",
  };
  return (
    <div className="rounded-xl border bg-card p-5">
      {text["标题"] ? <h2 className="text-lg font-semibold">{text["标题"]}</h2> : null}
      {Object.keys(text).length === 0 ? (
        <div className="text-sm leading-6 text-muted-foreground">
          <p>这节课还没有关联教案，或者教案还没有保存过内容。</p>
          <Button type="button" size="sm" variant="outline" className="mt-3" onClick={onGoLibrary}>去「教材与教案」写教案</Button>
        </div>
      ) : (
        <div className="mt-3 grid grid-cols-1 gap-x-8 gap-y-4 md:grid-cols-2">
          {Object.entries(text)
            .filter(([key]) => key !== "标题")
            .map(([key, value]) => (
              <div key={key} className={key === "stages" ? "md:col-span-2" : ""}>
                <p className="text-xs font-medium text-muted-foreground">{labels[key] ?? key}</p>
                <p className="mt-1 whitespace-pre-wrap text-sm leading-6">{value}</p>
              </div>
            ))}
        </div>
      )}
      <p className="mt-5 text-[11px] leading-4 text-muted-foreground">这里显示的是教案的当前版本。要修改请到「教材与教案」；每次修改生成新版本，这节课工作区里记的内容不受影响。</p>
    </div>
  );
}

function StageTab({
  stage,
  fields,
  value,
  busy,
  onChange,
  onSave,
  onAi,
}: {
  stage: WorkflowStage;
  fields: { key: string; label: string; placeholder: string }[];
  value: Record<string, string>;
  busy: string | null;
  onChange: (key: string, text: string) => void;
  onSave: () => void;
  onAi: () => void;
}) {
  return (
    <div className="rounded-xl border bg-card p-5">
      <p className="mb-4 text-xs leading-5 text-muted-foreground">
        {stage === "pre"
          ? "这是计划，可以反复修改。课堂上实际发生的事请记在「课中」。"
          : "这是实际记录。保存后留一个版本，历史版本可在「历次授课」和教案库里回看。"}
      </p>
      <div className="space-y-4">
        {fields.map((field) => (
          <div key={field.key}>
            <label className="mb-1 block text-sm font-medium" htmlFor={`${stage}-${field.key}`}>{field.label}</label>
            <textarea
              id={`${stage}-${field.key}`}
              value={value[field.key] ?? ""}
              onChange={(event) => onChange(field.key, event.target.value)}
              placeholder={field.placeholder}
              className="min-h-[96px] w-full rounded-lg border border-input bg-background px-3 py-2 text-sm leading-6"
            />
          </div>
        ))}
      </div>
      <div className="mt-5 flex flex-wrap items-center gap-2">
        <Button type="button" onClick={onSave} disabled={busy !== null}>
          {busy === `save-${stage}` ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Save className="h-4 w-4" />}
          保存{STAGE_LABEL[stage]}
        </Button>
        <Button type="button" variant="outline" onClick={() => void onAi()} disabled={busy !== null}>
          <MessageSquareText className="h-4 w-4" /> {stage === "pre" ? "AI 帮我补充" : stage === "during" ? "AI 整理记录" : "AI 协助写反思"}
        </Button>
        {stage === "post" ? <span className="flex items-center gap-1 text-xs text-muted-foreground"><ClipboardCheck className="h-3.5 w-3.5" /> 保存课后整理后，这节课记为已完成</span> : null}
      </div>
    </div>
  );
}

function HistoryTab({ history }: { history: WorkflowHistory[] }) {
  return (
    <div className="rounded-xl border bg-card p-5">
      {history.length === 0 ? (
        <p className="text-sm leading-6 text-muted-foreground">这份教案之前没有留下授课记录。</p>
      ) : (
        <div className="space-y-3">
          <p className="flex items-center gap-2 text-sm font-semibold"><History className="h-4 w-4" /> 这份教案以前是怎么上的</p>
          {history.map((item) => (
            <div key={item.id} className="rounded-lg border border-border/70 px-4 py-3 text-sm">
              <div className="flex flex-wrap gap-2">
                <span className="font-medium">{formatYmd(item.occurrenceDate)}</span>
                <span className="text-muted-foreground">第 {item.slot} 节 · {item.className ?? "不指定班级"}</span>
                <Badge variant="outline">{STAGE_LABEL[item.stage]}</Badge>
                <span className="text-muted-foreground">第 {item.workflowVersion} 次保存</span>
              </div>
              <p className="mt-1.5 whitespace-pre-wrap leading-6 text-muted-foreground">{allText(item.content)}</p>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function recordToText(content: Record<string, unknown>): Record<string, string> {
  const result: Record<string, string> = {};
  for (const [key, value] of Object.entries(content)) {
    result[key] = typeof value === "string" ? value : Array.isArray(value) ? value.map(String).join("\n") : JSON.stringify(value);
  }
  return result;
}

function planToText(content: Record<string, unknown>): Record<string, string> {
  const result = recordToText(content);
  const stages = content.stages;
  if (Array.isArray(stages)) {
    result.stages = stages
      .map((stage) => {
        if (typeof stage === "string") return stage;
        const record = stage as Record<string, unknown>;
        return [record.title, record.minutes ? `（${record.minutes} 分钟）` : "", record.detail ? `\n${record.detail}` : ""].filter(Boolean).join("");
      })
      .join("\n");
  }
  return result;
}

function firstText(content: Record<string, unknown>): string {
  for (const key of ["leftover", "improvement", "reflection", "notes"]) {
    const value = content[key];
    if (typeof value === "string" && value.trim()) return value.trim();
  }
  const first = Object.values(content).find((value) => typeof value === "string" && value.trim());
  return typeof first === "string" ? first.trim() : "";
}

function allText(content: Record<string, unknown>): string {
  const parts: string[] = [];
  const walk = (value: unknown) => {
    if (typeof value === "string") { if (value.trim()) parts.push(value.trim()); return; }
    if (Array.isArray(value)) { value.forEach(walk); return; }
    if (value && typeof value === "object") Object.values(value as Record<string, unknown>).forEach(walk);
  };
  Object.values(content).forEach(walk);
  return parts.join("\n");
}
