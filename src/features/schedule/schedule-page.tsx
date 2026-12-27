import { useCallback, useEffect, useMemo, useState, type FormEvent, type ReactNode } from "react";
import {
  ChevronLeft,
  ChevronRight,
  ClockAlert,
  History,
  LoaderCircle,
  Plus,
  Trash2,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ConfirmDialog, Modal, Notice, RiskCancelled, asErrorText, useRiskConfirm } from "@/components/ui/modal";
import { core } from "@/lib/commands";
import { DEFAULT_SLOT_TIMES, WEEKDAY_LABELS, addDays, formatYmd, formatTime, todayYmd, weekdayOf } from "@/lib/dates";
import { useCoreData } from "@/lib/use-core-data";
import type {
  Lesson,
  ScheduleAdjustmentHistory,
  ScheduleAdjustmentInput,
  ScheduleAdjustmentKind,
  ScheduleOccurrence,
  ScheduleSeriesCreateInput,
  ScheduleSeriesUpdateInput,
  ScheduleUpsertInput,
  Semester,
} from "@/types/contracts";

const KIND_LABEL: Record<ScheduleAdjustmentKind, string> = {
  reschedule: "调时间",
  room_change: "换教室",
  substitute: "代课",
  makeup: "补课",
  cancel: "停课",
};

const STATUS_LABEL: Record<ScheduleOccurrence["status"], string> = {
  scheduled: "待上",
  cancelled: "已停课",
  done: "已完成",
};

/** 编辑弹窗里"改到哪一天/哪一节"的表单。 */
type CourseForm = {
  occurrenceDate: string;
  slot: number;
  startTime: string;
  endTime: string;
  classId: string;
  subjectId: string;
  lessonId: string;
  room: string;
  notes: string;
};

type Editor =
  | { mode: "edit"; course: ScheduleOccurrence }
  | { mode: "single"; date: string; slot: number }
  | { mode: "series" }
  | null;

type SeriesForm = {
  weekday: number;
  slot: number;
  periods: number;
  parity: "all" | "odd" | "even";
  fromDate: string;
  toDate: string;
  classId: string;
  subjectId: string;
  lessonId: string;
  startTime: string;
  endTime: string;
  room: string;
  notes: string;
};

function slotTimes(slot: number): [string, string] {
  return DEFAULT_SLOT_TIMES[slot] ?? ["", ""];
}

/** "11月27日 周五" → "11月27日" */
function dateOnly(ymd: string): string {
  return formatYmd(ymd).split(" ")[0];
}

function formFromCourse(course: ScheduleOccurrence): CourseForm {
  const [start, end] = slotTimes(course.slot);
  return {
    occurrenceDate: course.occurrenceDate,
    slot: course.slot,
    startTime: course.startTime ?? start,
    endTime: course.endTime ?? end,
    classId: course.classId ?? "",
    subjectId: course.subjectId ?? "",
    lessonId: course.lessonId ?? "",
    room: course.room ?? "",
    notes: course.notes ?? "",
  };
}

function formForDate(date: string, slot: number, subjectId = ""): CourseForm {
  const [start, end] = slotTimes(slot);
  return {
    occurrenceDate: date,
    slot,
    startTime: start,
    endTime: end,
    classId: "",
    subjectId: subjectId,
    lessonId: "",
    room: "",
    notes: "",
  };
}

export function SchedulePage({ onOpenLesson }: { onOpenLesson: (occurrenceId: string) => void }) {
  const base = useCoreData();
  const [semesterId, setSemesterId] = useState("");
  const [view, setView] = useState<"week" | "month">("week");
  const [anchor, setAnchor] = useState(todayYmd());
  const [courses, setCourses] = useState<ScheduleOccurrence[]>([]);
  const [lessons, setLessons] = useState<Lesson[]>([]);
  const [history, setHistory] = useState<ScheduleAdjustmentHistory[]>([]);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [editor, setEditor] = useState<Editor>(null);
  const [deleting, setDeleting] = useState<ScheduleOccurrence | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  // 这节课留有授课记录时，本地核心先给风险说明，教师确认后才删除。
  const riskGuard = useRiskConfirm();

  const semester: Semester | null = useMemo(
    () => base.semesters.find((item) => item.id === semesterId) ?? base.currentSemester,
    [base.semesters, semesterId, base.currentSemester],
  );

  useEffect(() => {
    if (!semesterId && base.currentSemester) setSemesterId(base.currentSemester.id);
  }, [base.currentSemester, semesterId]);

  useEffect(() => {
    core.lessonList({}).then(setLessons).catch(() => setLessons([]));
  }, []);

  const range = useMemo(() => {
    if (view === "week") {
      const start = addDays(anchor, 1 - weekdayOf(anchor));
      return { from: start, to: addDays(start, 6) };
    }
    const first = `${anchor.slice(0, 7)}-01`;
    const start = addDays(first, 1 - weekdayOf(first));
    return { from: start, to: addDays(start, 41) };
  }, [anchor, view]);

  const loadCourses = useCallback(async () => {
    if (!semester) {
      setCourses([]);
      return;
    }
    const rows = await core.scheduleList({
      semesterId: semester.id,
      fromDate: range.from,
      toDate: range.to,
      includeCancelled: true,
      onlyMyClasses: false,
    });
    setCourses(rows);
  }, [semester, range.from, range.to]);

  useEffect(() => {
    void loadCourses().catch((cause) => setError(asErrorText(cause, "课表读取失败")));
  }, [loadCourses]);

  const loadHistory = useCallback(async () => {
    if (!semester) return;
    setHistory(await core.scheduleAdjustmentList({ fromDate: semester.startDate, toDate: semester.endDate }));
  }, [semester]);

  useEffect(() => {
    if (historyOpen) void loadHistory().catch((cause) => setError(asErrorText(cause, "调整历史读取失败")));
  }, [historyOpen, loadHistory]);

  async function run(key: string, action: () => Promise<string | void>) {
    setBusy(key);
    setError(null);
    setMessage(null);
    try {
      const text = await action();
      if (text) setMessage(text);
      await loadCourses();
      if (historyOpen) await loadHistory();
    } catch (cause) {
      if (cause instanceof RiskCancelled) return;
      setError(asErrorText(cause, "操作失败"));
    } finally {
      setBusy(null);
    }
  }

  const byDate = useMemo(() => {
    const map = new Map<string, ScheduleOccurrence[]>();
    for (const course of courses) {
      const list = map.get(course.occurrenceDate) ?? [];
      list.push(course);
      map.set(course.occurrenceDate, list);
    }
    for (const list of map.values()) list.sort((a, b) => a.slot - b.slot);
    return map;
  }, [courses]);

  const weekDays = useMemo(
    () => Array.from({ length: 7 }, (_, index) => addDays(range.from, index)),
    [range.from],
  );
  const maxSlot = useMemo(
    () => Math.max(8, ...courses.map((item) => item.slot)),
    [courses],
  );
  const today = todayYmd();
  const pageStep = view === "week" ? 7 : 28;

  function saveCourse(form: CourseForm, scope: "one" | "series", reason: string) {
    const subjectId = form.subjectId || undefined;
    const lesson = lessons.find((item) => item.id === form.lessonId);
    if (!editor || editor.mode !== "edit") {
      const request: ScheduleUpsertInput = {
        semesterId: semester!.id,
        occurrenceDate: form.occurrenceDate,
        slot: form.slot,
        classId: form.classId || undefined,
        subjectId,
        lessonId: lesson?.id,
        startTime: form.startTime || undefined,
        endTime: form.endTime || undefined,
        room: form.room.trim() || undefined,
        notes: form.notes.trim() || undefined,
      };
      void run("save", async () => {
        await core.scheduleUpsert(request);
        setEditor(null);
        return "已加入课表";
      });
      return;
    }
    const course = editor.course;
    const moved = form.occurrenceDate !== course.occurrenceDate || form.slot !== course.slot;
    if (scope === "series") {
      const request: ScheduleSeriesUpdateInput = {
        semesterId: course.semesterId,
        weekday: course.weekday ?? weekdayOf(course.occurrenceDate),
        slot: course.slot,
        classId: course.classId ?? undefined,
        subjectId: course.subjectId ?? undefined,
        fromDate: course.occurrenceDate,
        newWeekday: weekdayOf(form.occurrenceDate),
        newSlot: form.slot,
        classIdNew: form.classId || undefined,
        subjectIdNew: subjectId,
        lessonIdNew: form.lessonId || undefined,
        clearLesson: !form.lessonId,
        startTime: form.startTime || undefined,
        endTime: form.endTime || undefined,
        room: form.room.trim() || undefined,
        notes: form.notes.trim() || undefined,
      };
      void run("save", async () => {
        const result = await core.scheduleSeriesUpdate(request);
        setEditor(null);
        return `已从这天起修改整学期固定课程：改了 ${result.affected} 节${
          result.skipped ? `，${result.skipped} 节因目标时段已有课保持不动（${result.skippedDates.slice(0, 5).join("、")}${result.skippedDates.length > 5 ? "…" : ""}）` : ""
        }`;
      });
      return;
    }
    void run("save", async () => {
      if (moved) {
        const adjustment: ScheduleAdjustmentInput = {
          occurrenceId: course.id,
          adjustmentKind: "reschedule",
          targetDate: form.occurrenceDate,
          targetSlot: form.slot,
          reason: reason.trim() || "调整上课时间",
        };
        await core.scheduleAdjust(adjustment);
      }
      const request: ScheduleUpsertInput = {
        id: course.id,
        semesterId: course.semesterId,
        occurrenceDate: form.occurrenceDate,
        slot: form.slot,
        classId: form.classId || undefined,
        subjectId,
        lessonId: lesson?.id,
        startTime: form.startTime || undefined,
        endTime: form.endTime || undefined,
        room: form.room.trim() || undefined,
        notes: form.notes.trim() || undefined,
      };
      await core.scheduleUpsert(request);
      setEditor(null);
      return moved ? "已调课并保存，可在「调整历史」查看" : "已保存（只改这一天）";
    });
  }

  function applyAdjustment(kind: ScheduleAdjustmentKind, targetDate: string, targetSlot: number, newRoom: string, reason: string) {
    if (!editor || editor.mode !== "edit") return;
    const course = editor.course;
    if (!reason.trim()) {
      setError("临时调整必须写原因");
      return;
    }
    const request: ScheduleAdjustmentInput = {
      occurrenceId: course.id,
      adjustmentKind: kind,
      targetDate: kind === "reschedule" || kind === "makeup" ? targetDate : undefined,
      targetSlot: kind === "reschedule" || kind === "makeup" ? targetSlot : undefined,
      newRoom: kind === "room_change" ? newRoom.trim() : undefined,
      reason: reason.trim(),
    };
    void run(`adjust-${kind}`, async () => {
      await core.scheduleAdjust(request);
      setEditor(null);
      return `已登记「${KIND_LABEL[kind]}」`;
    });
  }

  function deleteCourse() {
    if (!deleting) return;
    const target = deleting;
    void run("delete", async () => {
      await riskGuard.withRisk((force) => core.scheduleDelete(target.id, force));
      setDeleting(null);
      return "已从课表删除";
    });
  }

  function createSeries(form: SeriesForm) {
    if (!semester) return;
    if (!form.subjectId) {
      setError("请选择学科");
      return;
    }
    const lesson = lessons.find((item) => item.id === form.lessonId);
    const request: ScheduleSeriesCreateInput = {
      semesterId: semester.id,
      weekday: form.weekday,
      slot: form.slot,
      periods: form.periods,
      weekParity: form.parity,
      fromDate: form.fromDate || undefined,
      toDate: form.toDate || undefined,
      classId: form.classId || undefined,
      subjectId: form.subjectId,
      lessonId: lesson?.id,
      startTime: form.startTime || undefined,
      endTime: form.endTime || undefined,
      room: form.room.trim() || undefined,
      notes: form.notes.trim() || undefined,
    };
    void run("series", async () => {
      const result = await core.scheduleSeriesCreate(request);
      setEditor(null);
      return `已排 ${result.affected} 节${
        result.skipped ? `；${result.skipped} 天因该时段已有课跳过：${result.skippedDates.slice(0, 5).join("、")}${result.skippedDates.length > 5 ? "…" : ""}` : ""
      }`;
    });
  }

  return (
    <div className="animate-enter mx-auto max-w-[1400px] px-7 py-8">
      <section className="flex flex-wrap items-end justify-between gap-6">
        <div>
          <h1 className="text-[28px] font-semibold tracking-tight">课程表</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            固定课程按学期展开成每一节的实例；点任意一节课可改单日或整学期，也可登记调课、换教室、补课、停课。
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <select
            value={semesterId}
            onChange={(event) => setSemesterId(event.target.value)}
            className="h-10 rounded-lg border border-input bg-background px-3 text-sm"
            aria-label="学期"
          >
            {base.semesters.map((item) => (
              <option key={item.id} value={item.id}>{item.name}{item.isCurrent ? "（当前）" : ""}</option>
            ))}
          </select>
          <div className="flex overflow-hidden rounded-lg border">
            {(["week", "month"] as const).map((item) => (
              <button
                key={item}
                type="button"
                onClick={() => setView(item)}
                className={`h-10 px-4 text-sm ${view === item ? "bg-primary text-primary-foreground" : "bg-background text-muted-foreground"}`}
              >
                {item === "week" ? "周视图" : "月视图"}
              </button>
            ))}
          </div>
          <Button type="button" variant="outline" onClick={() => setHistoryOpen((value) => !value)}>
            <History className="h-4 w-4" /> 调整历史
          </Button>
          <Button type="button" onClick={() => setEditor({ mode: "series" })}>
            <Plus className="h-4 w-4" /> 添加固定课程
          </Button>
        </div>
      </section>

      <Notice error={error} message={message} />

      <div className="mt-6 flex items-center justify-between">
        <div className="flex items-center gap-2">
          <Button type="button" variant="ghost" size="icon" onClick={() => setAnchor(addDays(anchor, -pageStep))} aria-label="上一段">
            <ChevronLeft className="h-4 w-4" />
          </Button>
          <span className="min-w-[200px] text-center text-sm font-medium">
            {view === "week"
              ? `${dateOnly(range.from)} – ${dateOnly(range.to)}`
              : `${Number(anchor.slice(0, 4))} 年 ${Number(anchor.slice(5, 7))} 月`}
          </span>
          <Button type="button" variant="ghost" size="icon" onClick={() => setAnchor(addDays(anchor, view === "week" ? 7 : 30))} aria-label="下一段">
            <ChevronRight className="h-4 w-4" />
          </Button>
          <Button type="button" variant="outline" size="sm" onClick={() => setAnchor(todayYmd())}>回到本周</Button>
        </div>
        <p className="text-xs text-muted-foreground">
          {semester ? `${semester.name} · ${semester.startDate} 至 ${semester.endDate}` : "尚未选择学期"}
        </p>
      </div>

      {view === "week" ? (
        <div className="mt-4 overflow-x-auto">
          <div className="grid min-w-[960px] grid-cols-[64px_repeat(7,minmax(0,1fr))] gap-px rounded-lg border bg-border">
            <div className="bg-card" />
            {weekDays.map((day) => (
              <div key={day} className={`bg-card px-2 py-2 text-center text-sm ${day === today ? "font-semibold text-primary" : ""}`}>
                {WEEKDAY_LABELS[weekdayOf(day) - 1]}
                <span className="ml-1 text-xs text-muted-foreground">{day.slice(5)}</span>
              </div>
            ))}
            {Array.from({ length: maxSlot }, (_, index) => index + 1).map((slot) => (
              <div key={slot} className="contents">
                <div className="bg-card px-2 py-2 text-center text-xs leading-5 text-muted-foreground">
                  <div>第 {slot} 节</div>
                  <div>{slotTimes(slot)[0]}</div>
                </div>
                {weekDays.map((day) => {
                  const items = byDate.get(day)?.filter((item) => item.slot === slot) ?? [];
                  return (
                    <button
                      key={day}
                      type="button"
                      onClick={() => (items[0] ? setEditor({ mode: "edit", course: items[0] }) : setEditor({ mode: "single", date: day, slot }))}
                      className={`min-h-[64px] bg-card p-1.5 text-left align-top transition-colors hover:bg-secondary/60 ${day === today ? "bg-primary/5" : ""}`}
                    >
                      {items.map((item) => (
                        <div
                          key={item.id}
                          className={`mb-1 rounded-md px-2 py-1 text-xs ${item.status === "cancelled" ? "bg-destructive/10 text-destructive line-through" : "bg-secondary"}`}
                        >
                          <div className="font-medium">
                            {item.subjectName ?? "未填学科"} {item.status === "done" ? "✓" : ""}
                          </div>
                          <div className="text-muted-foreground">
                            {item.className ?? "不指定班级"}{item.room ? ` · ${item.room}` : ""}
                          </div>
                        </div>
                      ))}
                    </button>
                  );
                })}
              </div>
            ))}
          </div>
        </div>
      ) : (
        <MonthGrid from={range.from} month={anchor.slice(0, 7)} byDate={byDate} today={today} onPick={(course) => setEditor({ mode: "edit", course })} onEmpty={(date) => setEditor({ mode: "single", date, slot: 1 })} />
      )}

      {historyOpen ? (
        <Card className="mt-6">
          <CardContent className="py-4">
            <h2 className="mb-3 flex items-center gap-2 text-base font-semibold"><History className="h-4 w-4" /> 本学期的调整历史</h2>
            {history.length === 0 ? <p className="text-sm text-muted-foreground">本学期还没有调课、换教室、补课或停课记录。</p> : null}
            <div className="space-y-1.5">
              {history.map((item) => (
                <div key={item.id} className="flex flex-wrap items-center gap-2 rounded-md border border-border/70 px-3 py-2 text-sm">
                  <Badge variant="outline">{KIND_LABEL[item.adjustmentKind as ScheduleAdjustmentKind] ?? item.adjustmentKind}</Badge>
                  <span>{item.subjectName ?? "课程"} · {item.className ?? ""}</span>
                  <span className="text-muted-foreground">
                    {item.occurrenceDate ? formatYmd(item.occurrenceDate).split(" ")[0] : ""}{item.slot ? ` 第 ${item.slot} 节` : ""}
                    {item.targetDate ? ` → ${formatYmd(item.targetDate).split(" ")[0]}${item.targetSlot ? ` 第 ${item.targetSlot} 节` : ""}` : ""}
                    {item.newRoom ? ` → ${item.newRoom}` : ""}
                  </span>
                  <span className="text-muted-foreground">原因：{item.reason}</span>
                  <span className="ml-auto text-xs text-muted-foreground">{formatTime(item.appliedAt)}</span>
                </div>
              ))}
            </div>
          </CardContent>
        </Card>
      ) : null}

      {editor?.mode === "edit" ? (
        <CourseEditor
          course={editor.course}
          lessons={lessons}
          teachingPairs={base.teachingPairs}
          activeClasses={base.activeClasses}
          subjects={base.subjects}
          busy={busy}
          error={error}
          onClose={() => setEditor(null)}
          onSave={(form, scope, reason) => saveCourse(form, scope, reason)}
          onAdjust={(kind, date, slot, room, reason) => applyAdjustment(kind, date, slot, room, reason)}
          onDelete={() => setDeleting(editor.course)}
          onOpenLesson={() => onOpenLesson(editor.course.id)}
        />
      ) : null}
      {editor?.mode === "single" ? (
        <SingleEditor
          date={editor.date}
          slot={editor.slot}
          lessons={lessons}
          teachingPairs={base.teachingPairs}
          activeClasses={base.activeClasses}
          subjects={base.subjects}
          busy={busy}
          error={error}
          onClose={() => setEditor(null)}
          onSave={(form) => saveCourse(form, "one", "")}
        />
      ) : null}
      {editor?.mode === "series" ? (
        <SeriesEditor semester={semester} lessons={lessons} teachingPairs={base.teachingPairs} activeClasses={base.activeClasses} subjects={base.subjects} busy={busy} error={error} onClose={() => setEditor(null)} onSubmit={createSeries} />
      ) : null}

      <ConfirmDialog
        open={deleting !== null}
        title="删除这节课？"
        message={
          deleting ? (
            <>
              将从课表删除 <b>{deleting.subjectName ?? "这节课"}</b>（{formatYmd(deleting.occurrenceDate)} 第 {deleting.slot} 节）。如果这节课已上完或已有课前 / 课中记录，会先告诉你具体影响，由你决定是否继续。
            </>
          ) : null
        }
        confirmLabel="删除"
        destructive
        busy={busy === "delete"}
        onConfirm={deleteCourse}
        onCancel={() => setDeleting(null)}
      />
      {riskGuard.dialog}
    </div>
  );
}

function MonthGrid({
  from,
  month,
  byDate,
  today,
  onPick,
  onEmpty,
}: {
  from: string;
  month: string;
  byDate: Map<string, ScheduleOccurrence[]>;
  today: string;
  onPick: (course: ScheduleOccurrence) => void;
  onEmpty: (date: string) => void;
}) {
  const days = Array.from({ length: 42 }, (_, index) => addDays(from, index));
  return (
    <div className="mt-4 grid grid-cols-7 gap-px overflow-hidden rounded-lg border bg-border">
      {WEEKDAY_LABELS.map((label) => (
        <div key={label} className="bg-card py-2 text-center text-xs font-medium text-muted-foreground">{label}</div>
      ))}
      {days.map((day) => {
        const items = byDate.get(day) ?? [];
        const outside = day.slice(0, 7) !== month;
        return (
          <button
            key={day}
            type="button"
            onClick={() => (items[0] ? onPick(items[0]) : onEmpty(day))}
            className={`min-h-[96px] bg-card p-1.5 text-left align-top hover:bg-secondary/60 ${outside ? "opacity-45" : ""}`}
          >
            <div className={`text-xs ${day === today ? "font-semibold text-primary" : "text-muted-foreground"}`}>{Number(day.slice(8, 10))}</div>
            {items.slice(0, 4).map((item) => (
              <div key={item.id} className={`mt-0.5 truncate rounded px-1 text-[11px] ${item.status === "cancelled" ? "text-destructive line-through" : ""}`}>
                {item.slot}·{item.subjectName ?? "未填"}
              </div>
            ))}
            {items.length > 4 ? <div className="text-[11px] text-muted-foreground">+{items.length - 4}</div> : null}
          </button>
        );
      })}
    </div>
  );
}

/** 班级 / 学科 / 教案 三个下拉，新增与编辑共用。 */
type CourseFieldsForm = Pick<CourseForm, "classId" | "subjectId" | "lessonId" | "room" | "notes">;

function CourseFields({
  form,
  lessons,
  teachingPairs,
  activeClasses,
  subjects,
  onChange,
}: {
  form: CourseFieldsForm;
  lessons: Lesson[];
  teachingPairs: { classId: string; subjectId: string }[];
  activeClasses: { id: string; name: string }[];
  subjects: { id: string; name: string }[];
  onChange: (patch: Partial<CourseFieldsForm>) => void;
}) {
  const subjectLessons = lessons.filter((item) => !form.subjectId || item.subjectId === form.subjectId);
  return (
    <div className="grid grid-cols-2 gap-3">
      <Field label="班级">
        <select value={form.classId} onChange={(event) => onChange({ classId: event.target.value })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
          <option value="">不指定班级（个人事务）</option>
          {activeClasses.map((item) => (
            <option key={item.id} value={item.id}>{item.name}</option>
          ))}
        </select>
      </Field>
      <Field label="学科">
        <select value={form.subjectId} onChange={(event) => onChange({ subjectId: event.target.value, lessonId: "" })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
          <option value="">不指定学科</option>
          {subjects.map((item) => (
            <option key={item.id} value={item.id}>{item.name}</option>
          ))}
        </select>
      </Field>
      <Field label="关联教案（同一份教案可挂多节课）" className="col-span-2">
        <select value={form.lessonId} onChange={(event) => onChange({ lessonId: event.target.value })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
          <option value="">不关联教案</option>
          {subjectLessons.map((item) => (
            <option key={item.id} value={item.id}>{item.title}</option>
          ))}
        </select>
      </Field>
      <Field label="上课教室">
        <Input value={form.room} onChange={(event) => onChange({ room: event.target.value })} placeholder="本班教室" />
      </Field>
      <Field label="备注">
        <Input value={form.notes} onChange={(event) => onChange({ notes: event.target.value })} placeholder="可选" />
      </Field>
      <p className="col-span-2 text-[11px] leading-4 text-muted-foreground">
        教室一栏只能填本软件里记录的内容；和其他老师的课是否撞教室，本机没有全校课表，无法判断。
        {teachingPairs.length === 0 ? " 你还没有任教关系，班级可先随便选，之后到「教师与班级」补。" : ""}
      </p>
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

function CourseEditor({
  course,
  lessons,
  teachingPairs,
  activeClasses,
  subjects,
  busy,
  error,
  onClose,
  onSave,
  onAdjust,
  onDelete,
  onOpenLesson,
}: {
  course: ScheduleOccurrence;
  lessons: Lesson[];
  teachingPairs: { classId: string; subjectId: string }[];
  activeClasses: { id: string; name: string }[];
  subjects: { id: string; name: string }[];
  busy: string | null;
  error: string | null;
  onClose: () => void;
  onSave: (form: CourseForm, scope: "one" | "series", reason: string) => void;
  onAdjust: (kind: ScheduleAdjustmentKind, date: string, slot: number, room: string, reason: string) => void;
  onDelete: () => void;
  onOpenLesson: () => void;
}) {
  const [form, setForm] = useState<CourseForm>(() => formFromCourse(course));
  const [scope, setScope] = useState<"one" | "series">("one");
  const [reason, setReason] = useState("");
  const [adjust, setAdjust] = useState<{ kind: ScheduleAdjustmentKind; date: string; slot: number; room: string }>({
    kind: "reschedule",
    date: course.occurrenceDate,
    slot: course.slot,
    room: course.room ?? "",
  });
  const [adjustReason, setAdjustReason] = useState("");
  const [showAdjust, setShowAdjust] = useState(false);
  const moved = form.occurrenceDate !== course.occurrenceDate || form.slot !== course.slot;
  const patch = (value: Partial<CourseForm>) => setForm((current) => ({ ...current, ...value }));

  return (
    <Modal
      title={`编辑：${course.subjectName ?? "课程"} · ${formatYmd(course.occurrenceDate)} 第 ${course.slot} 节`}
      description={
        course.isRecurring
          ? "这是固定课程的一节。可以只改这一天，也可以从这天起改整个学期的同一门课。"
          : "单次课程，修改只影响这一天。"
      }
      onClose={onClose}
      footer={
        <>
          <Button type="button" variant="destructive" onClick={onDelete} disabled={busy !== null}>
            <Trash2 className="h-4 w-4" /> 删除
          </Button>
          <Button type="button" variant="outline" onClick={onOpenLesson}>进入备课</Button>
          <Button type="button" variant="outline" onClick={onClose}>取消</Button>
          <Button type="button" onClick={() => onSave(form, scope, reason)} disabled={busy !== null || (moved && scope === "one" && !reason.trim())}>
            {busy === "save" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
            {scope === "series" ? "从这天起改整学期" : "保存这一天"}
          </Button>
        </>
      }
    >
      <Notice error={error} message={null} />
      <form onSubmit={(event: FormEvent) => { event.preventDefault(); onSave(form, scope, reason); }} className="space-y-4">
        <div className="grid grid-cols-3 gap-3">
          <Field label="日期">
            <Input type="date" value={form.occurrenceDate} onChange={(event) => patch({ occurrenceDate: event.target.value })} />
          </Field>
          <Field label="节次">
            <select
              value={form.slot}
              onChange={(event) => {
                const slot = Number(event.target.value);
                const [start, end] = slotTimes(slot);
                patch({ slot, startTime: form.startTime || start, endTime: form.endTime || end });
              }}
              className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
            >
              {Array.from({ length: 12 }, (_, index) => index + 1).map((slot) => (
                <option key={slot} value={slot}>第 {slot} 节</option>
              ))}
            </select>
          </Field>
          <Field label="状态">
            <Input value={STATUS_LABEL[course.status]} readOnly className="bg-secondary/40" />
          </Field>
          <Field label="开始时间">
            <Input value={form.startTime} onChange={(event) => patch({ startTime: event.target.value })} placeholder="08:00" />
          </Field>
          <Field label="结束时间">
            <Input value={form.endTime} onChange={(event) => patch({ endTime: event.target.value })} placeholder="08:45" />
          </Field>
        </div>
        {course.isRecurring ? (
          <div className="rounded-lg border border-border p-3">
            <p className="mb-2 text-xs font-medium text-muted-foreground">修改范围</p>
            <div className="flex flex-wrap gap-4 text-sm">
              <label className="flex items-center gap-2">
                <input type="radio" name="scope" checked={scope === "one"} onChange={() => setScope("one")} /> 只修改这一天
              </label>
              <label className="flex items-center gap-2">
                <input type="radio" name="scope" checked={scope === "series"} onChange={() => setScope("series")} /> 从这天起，修改整个学期的这门课
              </label>
            </div>
            {scope === "series" ? (
              <p className="mt-2 text-xs leading-5 text-muted-foreground">
                会改动同学期、同星期、同节次的所有还没上的课。换了星期或节次时，目标时段已经有课的那几天不会被改动，并会告诉你具体是哪几天。
              </p>
            ) : null}
          </div>
        ) : null}
        {moved && scope === "one" ? (
          <Field label="改了日期或节次，请写调课原因（会记入调整历史）">
            <Input value={reason} onChange={(event) => setReason(event.target.value)} placeholder="例：教研活动，与周三第 3 节对调" />
          </Field>
        ) : null}
        <CourseFields form={form} lessons={lessons} teachingPairs={teachingPairs} activeClasses={activeClasses} subjects={subjects} onChange={patch} />

        <div className="rounded-lg border border-border p-3">
          <button type="button" className="flex items-center gap-2 text-sm font-medium" onClick={() => setShowAdjust((value) => !value)}>
            <ClockAlert className="h-4 w-4" /> 临时调整（调时间 / 换教室 / 补课 / 停课）
          </button>
          {showAdjust ? (
            <div className="mt-3 space-y-3">
              <div className="grid grid-cols-2 gap-3">
                <Field label="调整类型">
                  <select value={adjust.kind} onChange={(event) => setAdjust({ ...adjust, kind: event.target.value as ScheduleAdjustmentKind })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
                    <option value="reschedule">调时间</option>
                    <option value="room_change">换教室</option>
                    <option value="makeup">补课（原课停上，另找时间）</option>
                    <option value="cancel">停课</option>
                  </select>
                </Field>
                {adjust.kind === "room_change" ? (
                  <Field label="新教室">
                    <Input value={adjust.room} onChange={(event) => setAdjust({ ...adjust, room: event.target.value })} />
                  </Field>
                ) : adjust.kind === "cancel" ? null : (
                  <>
                    <Field label="调到哪天">
                      <Input type="date" value={adjust.date} onChange={(event) => setAdjust({ ...adjust, date: event.target.value })} />
                    </Field>
                    <Field label="调到第几节">
                      <select value={adjust.slot} onChange={(event) => setAdjust({ ...adjust, slot: Number(event.target.value) })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
                        {Array.from({ length: 12 }, (_, index) => index + 1).map((slot) => (
                          <option key={slot} value={slot}>第 {slot} 节</option>
                        ))}
                      </select>
                    </Field>
                  </>
                )}
              </div>
              <Field label="原因（必填）">
                <Input value={adjustReason} onChange={(event) => setAdjustReason(event.target.value)} placeholder="例：外出培训" />
              </Field>
              <Button type="button" variant="outline" onClick={() => onAdjust(adjust.kind, adjust.date, adjust.slot, adjust.room, adjustReason)} disabled={busy !== null || !adjustReason.trim()}>
                {busy?.startsWith("adjust-") ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                登记{KIND_LABEL[adjust.kind]}
              </Button>
              <p className="text-[11px] leading-4 text-muted-foreground">「代课」需要先在系统里有另一位教师的档案，当前版本暂不提供录入入口，所以这里没有列出。</p>
            </div>
          ) : null}
        </div>
      </form>
    </Modal>
  );
}

function SingleEditor({
  date,
  slot,
  lessons,
  teachingPairs,
  activeClasses,
  subjects,
  busy,
  error,
  onClose,
  onSave,
}: {
  date: string;
  slot: number;
  lessons: Lesson[];
  teachingPairs: { classId: string; subjectId: string }[];
  activeClasses: { id: string; name: string }[];
  subjects: { id: string; name: string }[];
  busy: string | null;
  error: string | null;
  onClose: () => void;
  onSave: (form: CourseForm) => void;
}) {
  const [form, setForm] = useState<CourseForm>(() => formForDate(date, slot));
  return (
    <Modal
      title={`添加单次课程：${formatYmd(date)} 第 ${slot} 节`}
      description="只上一次的课（如临时补上、代上）。每周都上的课请用「添加固定课程」。"
      onClose={onClose}
      footer={
        <>
          <Button type="button" variant="outline" onClick={onClose}>取消</Button>
          <Button type="button" onClick={() => onSave(form)} disabled={busy !== null}>加入课表</Button>
        </>
      }
    >
      <Notice error={error} message={null} />
      <form onSubmit={(event: FormEvent) => { event.preventDefault(); onSave(form); }} className="space-y-4">
        <div className="grid grid-cols-4 gap-3">
          <Field label="日期">
            <Input type="date" value={form.occurrenceDate} onChange={(event) => setForm({ ...form, occurrenceDate: event.target.value })} />
          </Field>
          <Field label="节次">
            <select value={form.slot} onChange={(event) => setForm({ ...form, slot: Number(event.target.value) })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
              {Array.from({ length: 12 }, (_, index) => index + 1).map((item) => (
                <option key={item} value={item}>第 {item} 节</option>
              ))}
            </select>
          </Field>
          <Field label="开始">
            <Input value={form.startTime} onChange={(event) => setForm({ ...form, startTime: event.target.value })} />
          </Field>
          <Field label="结束">
            <Input value={form.endTime} onChange={(event) => setForm({ ...form, endTime: event.target.value })} />
          </Field>
        </div>
        <CourseFields form={form} lessons={lessons} teachingPairs={teachingPairs} activeClasses={activeClasses} subjects={subjects} onChange={(patch) => setForm((current) => ({ ...current, ...patch }))} />
      </form>
    </Modal>
  );
}

function SeriesEditor({
  semester,
  lessons,
  teachingPairs,
  activeClasses,
  subjects,
  busy,
  error,
  onClose,
  onSubmit,
}: {
  semester: Semester | null;
  lessons: Lesson[];
  teachingPairs: { classId: string; subjectId: string }[];
  activeClasses: { id: string; name: string }[];
  subjects: { id: string; name: string }[];
  busy: string | null;
  error: string | null;
  onClose: () => void;
  onSubmit: (form: SeriesForm) => void;
}) {
  const [start, end] = slotTimes(1);
  const [form, setForm] = useState<SeriesForm>({
    weekday: 1,
    slot: 1,
    periods: 1,
    parity: "all",
    fromDate: semester?.startDate ?? todayYmd(),
    toDate: semester?.endDate ?? todayYmd(),
    classId: "",
    subjectId: "",
    lessonId: "",
    startTime: start,
    endTime: end,
    room: "",
    notes: "",
  });
  const patch = (value: Partial<SeriesForm>) => setForm((current) => ({ ...current, ...value }));
  return (
    <Modal
      title="添加固定课程"
      description="按学期起止日期，把每个上课日自动排成一节节的课。连堂、单双周都可以设。"
      onClose={onClose}
      footer={
        <>
          <Button type="button" variant="outline" onClick={onClose}>取消</Button>
          <Button type="button" onClick={() => onSubmit(form)} disabled={busy !== null || !form.subjectId}>
            {busy === "series" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
            按学期排课
          </Button>
        </>
      }
    >
      <Notice error={error} message={null} />
      <form onSubmit={(event: FormEvent) => { event.preventDefault(); onSubmit(form); }} className="space-y-4">
        <div className="grid grid-cols-4 gap-3">
          <Field label="星期">
            <select value={form.weekday} onChange={(event) => patch({ weekday: Number(event.target.value) })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
              {WEEKDAY_LABELS.map((label, index) => (
                <option key={label} value={index + 1}>{label}</option>
              ))}
            </select>
          </Field>
          <Field label="起始节次">
            <select
              value={form.slot}
              onChange={(event) => {
                const slot = Number(event.target.value);
                const [slotStart, slotEnd] = slotTimes(slot);
                patch({ slot, startTime: slotStart, endTime: slotEnd });
              }}
              className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
            >
              {Array.from({ length: 12 }, (_, index) => index + 1).map((item) => (
                <option key={item} value={item}>第 {item} 节</option>
              ))}
            </select>
          </Field>
          <Field label="连堂节数">
            <select value={form.periods} onChange={(event) => patch({ periods: Number(event.target.value) })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
              {[1, 2, 3].map((item) => (
                <option key={item} value={item}>{item} 节</option>
              ))}
            </select>
          </Field>
          <Field label="周期">
            <select value={form.parity} onChange={(event) => patch({ parity: event.target.value as SeriesForm["parity"] })} className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm">
              <option value="all">每周</option>
              <option value="odd">单周</option>
              <option value="even">双周</option>
            </select>
          </Field>
          <Field label="开始日期">
            <Input type="date" value={form.fromDate} min={semester?.startDate} max={semester?.endDate} onChange={(event) => patch({ fromDate: event.target.value })} />
          </Field>
          <Field label="结束日期">
            <Input type="date" value={form.toDate} min={semester?.startDate} max={semester?.endDate} onChange={(event) => patch({ toDate: event.target.value })} />
          </Field>
          <Field label="开始时间">
            <Input value={form.startTime} onChange={(event) => patch({ startTime: event.target.value })} />
          </Field>
          <Field label="结束时间">
            <Input value={form.endTime} onChange={(event) => patch({ endTime: event.target.value })} />
          </Field>
        </div>
        <CourseFields form={form} lessons={lessons} teachingPairs={teachingPairs} activeClasses={activeClasses} subjects={subjects} onChange={patch} />
        <p className="text-[11px] leading-4 text-muted-foreground">
          单双周按学期开始日期所在的那一周算第 1 周。某些日子该时段已经有课，那几天会跳过并告诉你。
        </p>
      </form>
    </Modal>
  );
}
