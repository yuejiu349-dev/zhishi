/**
 * 第二阶段页面的界面冒烟测试：把 core 命令换成模拟实现，真实挂载页面，
 * 检查页面不崩、读到数据后能显示出来、关键按钮调的是预期命令。
 *
 * 运行：npm i -D vitest jsdom @testing-library/react && npx vitest run
 * 后端逻辑由 src-tauri/tests/t12-workbench.rs、t14-phase2.rs 用真实数据库覆盖，这里不重复。
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { CoreCommandError } from "@/lib/commands";

type Call = { name: string; args: unknown[] };
const calls: Call[] = [];
const handlers: Record<string, (...args: unknown[]) => unknown> = {};

const today = new Date();
const pad = (value: number) => String(value).padStart(2, "0");
const ymd = (date: Date) => `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
const shift = (days: number) => {
  const next = new Date(today);
  next.setDate(next.getDate() + days);
  return ymd(next);
};
const TODAY = ymd(today);

const NOW = `${TODAY}T08:00:00Z`;

vi.mock("@/lib/commands", () => {
  type Risk = { summary: string; impact: string[]; reversible: boolean; advice: string };
  class CoreCommandError extends Error {
    code: string;
    hint?: string;
    risk?: Risk;
    constructor(code: string, message: string, hint?: string, _detail?: unknown, risk?: Risk) {
      super(message);
      this.code = code;
      this.hint = hint;
      this.risk = risk;
    }
  }
  return {
    CoreCommandError,
    riskOf: (cause: unknown) => (cause instanceof CoreCommandError && cause.risk ? cause.risk : null),
    core: new Proxy(
      {},
      {
        get: (_target, name: string) => (...args: unknown[]) => {
          calls.push({ name, args });
          return Promise.resolve().then(() => {
            const handler = handlers[name];
            if (!handler) throw new CoreCommandError("E_INTERNAL", `模拟后端没有实现命令 ${name}`);
            return handler(...args);
          });
        },
      },
    ),
  };
});

/** 模拟“本地核心先给风险说明”的删除命令：不带 force 时抛风险错误，带 force 时才真正删除。 */
function riskyDelete(label: string) {
  return (id: string, force = false) => {
    if (!force) {
      throw new CoreCommandError("E_CONFLICT", `${label}删除前请确认`, undefined, undefined, {
        summary: `${label}留有记录，删除前请确认`,
        impact: [`${label}有 1 条课前 / 课中 / 课后记录`, "删除后记录不再显示"],
        reversible: false,
        advice: "如果只是这周不上，建议改用停课",
      });
    }
    return { deleted: 1 };
  };
}

/** 当前最上层的弹窗（同时有确认框和风险框时，风险框在后面渲染、盖在上面）。 */
const topDialog = () => {
  const dialogs = screen.getAllByRole("dialog");
  return dialogs[dialogs.length - 1];
};

const teacher = { id: "t1", name: "王腾", title: "数学教师", primarySubjectId: "sub1", updatedAt: NOW };
const semester = { id: "s1", academicYearId: "y1", name: "2026 秋季", seq: 1, startDate: shift(-60), endDate: shift(120), isCurrent: true };
const klass = { id: "c1", name: "三年级 1 班", grade: "三年级", academicYearId: "y1", classNo: 1, status: "active", studentCount: 40, headTeacherName: null, subjectTeachers: [], updatedAt: NOW };
const course = {
  id: "o1", semesterId: "s1", classId: "c1", subjectId: "sub1", teacherId: "t1", lessonId: "l1",
  occurrenceDate: TODAY, slot: 2, startTime: "08:50", endTime: "09:30", room: "本班教室", isRecurring: true,
  weekday: 5, status: "scheduled", notes: "带计数器", rowVersion: 1, createdAt: NOW, updatedAt: NOW,
  className: "三年级 1 班", subjectName: "数学", lessonTitle: "分数的初步认识",
};
const task = {
  id: "task1", typeId: "tt1", typeName: "个人", scopeType: "personal", scopeId: "t1", title: "打印口算题",
  description: null, dueAt: shift(-1), remindAt: null, status: "todo", priority: 2, assigneeTeacherId: "t1",
  relatedClassId: null, relatedStudentId: null, source: "manual", sourceRef: "o1", archivedAt: null,
  rowVersion: 1, createdAt: NOW, updatedAt: NOW,
};
const note = {
  id: "n1", teacherId: "t1", content: "小数点搬家导入", category: "inbox", occurredAt: NOW, classId: null,
  studentId: null, lessonId: null, occurrenceId: null, taskId: null, rowVersion: 1, createdAt: NOW, updatedAt: NOW, className: null,
};
const lesson = {
  id: "l1", authorTeacherId: "t1", scopeType: "personal", scopeId: "t1", title: "分数的初步认识", subjectId: "sub1",
  grade: "三年级", textbookId: "tb1", chapterId: "ch1", semesterId: "s1", teachingAssignmentId: null, templateId: null,
  currentVersionId: "v1", lessonDate: null, status: "active", visibility: "private", rowVersion: 1, createdAt: NOW,
  updatedAt: NOW, versionCount: 1,
};
const version = {
  id: "v1", lessonId: "l1", versionNo: 1, source: "manual", parentVersionId: null, title: "分数的初步认识",
  content: { objectives: "初步认识几分之一", keyPoints: "平均分", preparation: "圆片", activities: "折一折", stages: [{ title: "导入", detail: "分月饼", minutes: "5" }], blackboard: "几分之一", homework: "练习二十" },
  aiRequestId: null, note: null, createdAt: NOW,
};
const textbook = { id: "tb1", subjectId: "sub1", subjectName: "数学", name: "三年级上册", edition: "人教版", grade: "三年级", isArchived: false, chapterCount: 1, lessonCount: 1, createdAt: NOW, updatedAt: NOW };
const chapter = { id: "ch1", textbookId: "tb1", parentId: null, seq: 1, title: "第八单元 分数的初步认识", isPeriod: false, lessonCount: 1, children: [] };
const provider = { id: "p1", name: "本地模型", kind: "ollama", baseUrl: "http://127.0.0.1:11434", defaultModel: "qwen2.5", paramsJson: null, hasKey: false, isDefault: true, status: "enabled", lastTestedAt: null, updatedAt: NOW };

function installDefaultHandlers() {
  Object.assign(handlers, {
    teacherMe: () => teacher,
    yearList: () => [{ id: "y1", name: "2026–2027", startDate: shift(-120), endDate: shift(240), isCurrent: true }],
    semesterList: () => [semester],
    classList: () => [klass],
    subjectList: () => [{ id: "sub1", code: "MA", name: "数学", stage: "primary" }],
    teachingAssignList: () => [{ id: "ta1", teacherId: "t1", classId: "c1", subjectId: "sub1", semesterId: "s1", assignmentKind: "regular", startDate: semester.startDate, endDate: null, status: "active", replacedAssignmentId: null, note: null, voidedAt: null, voidReason: null }],
    adminTypeList: () => [{ id: "tt1", name: "个人", icon: null, fieldSchema: null, checklistTemplate: null, defaultDueOffsetDays: null, isBuiltin: true }],
    todayOverview: () => ({ today: TODAY, weekday: 5, weekdayLabel: "周五", courseCount: 1, unscheduledPreps: 0, overdueTasks: 1, todoToday: 1 }),
    scheduleList: () => [course],
    adminTaskList: () => [task],
    quickNoteList: () => [note],
    quickNoteSave: (request: { content: string; category: string }) => ({ ...note, id: "n2", content: request.content, category: request.category }),
    workflowPrevious: () => ({ id: "w0", occurrenceId: "o0", lessonId: "l1", stage: "post", workflowVersion: 1, content: { leftover: "下节课复习进位加法" }, capturedAt: NOW }),
    workflowList: () => [{ id: "w1", occurrenceId: "o1", lessonId: "l1", stage: "pre", workflowVersion: 1, content: { goals: "认识几分之一" }, capturedAt: NOW }],
    workflowLessonHistory: () => [{ id: "w0", occurrenceId: "o0", occurrenceDate: shift(-7), slot: 2, className: "三年级 1 班", subjectName: "数学", stage: "post", workflowVersion: 1, content: { reflection: "折纸活动用时偏长" }, capturedAt: NOW }],
    lessonList: () => [lesson],
    lessonVersionList: () => [version],
    lessonVersionGet: () => version,
    textbookList: () => [textbook],
    chapterTree: () => [chapter],
    attachmentList: () => [{ id: "a1", sha256: "abc", fileName: "课件：分数.pptx", mime: "application/vnd.ms-powerpoint", sizeBytes: 2048, createdAt: NOW, links: [{ linkId: "lk1", linkType: "lesson", targetId: "l1", targetLabel: "分数的初步认识" }] }],
    attachmentUnlink: (linkId: string) => ({ removed: linkId === "lk1" ? 1 : 0 }),
    aiProviderList: () => [provider],
    aiProviderTest: () => ({ ok: true, latencyMs: 318, errorCode: null, message: "连接正常", testedAt: NOW }),
    scheduleAdjustmentList: () => [{ id: "ad1", occurrenceId: "o1", adjustmentKind: "room_change", targetDate: null, targetSlot: null, newRoom: "实验楼 201", reason: "投影仪坏了", appliedAt: NOW, occurrenceDate: TODAY, slot: 2, className: "三年级 1 班", subjectName: "数学" }],
  });
}

async function importPage<T>(loader: () => Promise<{ [key: string]: T }>) {
  return (await loader()) as { [key: string]: T };
}

beforeEach(() => {
  calls.length = 0;
  installDefaultHandlers();
});
afterEach(cleanup);

const names = () => calls.map((call) => call.name);
/** 页面上不该有任何弹窗：删除确认只能在用户点了删除按钮之后出现。 */
const expectNoDialog = () => expect(screen.queryByRole("dialog")).toBeNull();
const dialogTitles = () => screen.queryAllByRole("dialog").map((node) => node.getAttribute("aria-label"));

describe("首页工作台", () => {
  it("显示教师、今日课程、上次课后遗留、逾期待办和随手记录；记一条会调 quickNoteSave", async () => {
    const { TodayPage } = await importPage(() => import("@/features/today/today-page"));
    render(<TodayPage onOpenLesson={() => undefined} />);
    expect(await screen.findByText(/教案：分数的初步认识 · 备注：带计数器/)).toBeTruthy();
    expect(await screen.findByText(/下节课复习进位加法/)).toBeTruthy();
    expect(screen.getByText("打印口算题")).toBeTruthy();
    expect(screen.getByText("已逾期任务")).toBeTruthy();
    expect(screen.getByText("小数点搬家导入")).toBeTruthy();
    expect(screen.getByText("第 2 节")).toBeTruthy();
    expectNoDialog();

    const input = screen.getByPlaceholderText("课堂上想到的、路上看到的教学点子，先记下来");
    fireEvent.change(input, { target: { value: "用磁扣演示平均分" } });
    fireEvent.click(screen.getByRole("button", { name: "记下" }));
    await waitFor(() => {
      const save = calls.find((call) => call.name === "quickNoteSave");
      expect(save).toBeTruthy();
      expect((save!.args[0] as { content: string }).content).toBe("用磁扣演示平均分");
    });
    expect(names()).toEqual(expect.arrayContaining(["todayOverview", "scheduleList", "adminTaskList", "quickNoteList", "workflowPrevious"]));
  });
});

describe("课程表", () => {
  it("周视图排上课；能打开调整历史；新增固定课程对话框带单双周与起止日期", async () => {
    const { SchedulePage } = await importPage(() => import("@/features/schedule/schedule-page"));
    render(<SchedulePage onOpenLesson={() => undefined} />);
    expect(await screen.findByText("添加固定课程")).toBeTruthy();
    // 周视图的格子：学科 + 班级 + 教室，点开可编辑。
    expect(await screen.findByRole("button", { name: /数学\s*三年级 1 班\s*·\s*本班教室/ })).toBeTruthy();
    // 首次进入不得出现“删除这节课？”
    expectNoDialog();
    expect(screen.queryByText("删除这节课？")).toBeNull();

    // 主动点删除 → 弹确认 → Esc 关闭 → 不执行删除、弹窗消失
    fireEvent.click(screen.getByRole("button", { name: /数学\s*三年级 1 班\s*·\s*本班教室/ }));
    fireEvent.click(await screen.findByRole("button", { name: /^删除$/ }));
    expect(await screen.findByText("删除这节课？")).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(screen.queryByText("删除这节课？")).toBeNull());
    expect(names()).not.toContain("scheduleDelete");
    expectNoDialog();

    fireEvent.click(screen.getByRole("button", { name: /调整历史/ }));
    expect(await screen.findByText(/实验楼 201/)).toBeTruthy();
    expect(screen.getByText(/原因：投影仪坏了/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /添加固定课程/ }));
    expect(await screen.findByText("开始日期")).toBeTruthy();
    expect(screen.getByText("结束日期")).toBeTruthy();
    expect(screen.getByRole("option", { name: "双周" })).toBeTruthy();
    expect(names()).toContain("scheduleAdjustmentList");
  });

  it("留有授课记录的课：删除时先说明影响；点取消不删，点“仍然继续”才带 force 删除", async () => {
    handlers.scheduleDelete = riskyDelete("这节课");
    const { SchedulePage } = await importPage(() => import("@/features/schedule/schedule-page"));
    render(<SchedulePage onOpenLesson={() => undefined} />);
    fireEvent.click(await screen.findByRole("button", { name: /数学\s*三年级 1 班\s*·\s*本班教室/ }));
    fireEvent.click(await screen.findByRole("button", { name: /^删除$/ }));

    // 确认框按 aria-label 精确定位（页面里可能还有别的“删除”按钮）
    const confirmBox = () =>
      screen.getAllByRole("dialog").find((node) => node.getAttribute("aria-label") === "删除这节课？")!;
    fireEvent.click(within(confirmBox()).getByRole("button", { name: /^删除$/ }));

    // 诊断：确认删除按钮是否真的调到了 scheduleDelete
    await waitFor(() => expect(calls.filter((call) => call.name === "scheduleDelete")).toHaveLength(1));
    expect(await within(topDialog()).findByText("继续之前请确认")).toBeTruthy();
    expect(within(topDialog()).getByText("这节课有 1 条课前 / 课中 / 课后记录")).toBeTruthy();
    expect(within(topDialog()).getByText(/停课/)).toBeTruthy();
    await waitFor(() => expect(calls.filter((call) => call.name === "scheduleDelete").map((call) => call.args)).toEqual([["o1", false]]));

    // 取消：风险框关掉，没有带 force 的调用，课还在
    fireEvent.click(within(topDialog()).getByRole("button", { name: "取消" }));
    await waitFor(() => expect(screen.queryByText("继续之前请确认")).toBeNull());
    expect(calls.filter((call) => call.name === "scheduleDelete")).toHaveLength(1);
    expect(screen.getByText("删除这节课？")).toBeTruthy();

    // 再点确认框的“删除”→ 风险框 → “仍然继续”：带 force 删除，弹窗全部关闭
    fireEvent.click(within(topDialog()).getByRole("button", { name: /^删除$/ }));
    await waitFor(() => {
      const dialog = topDialog();
      expect(within(dialog).getByRole("button", { name: "仍然继续" })).toBeTruthy();
    });
    fireEvent.click(within(topDialog()).getByRole("button", { name: "仍然继续" }));
    await waitFor(() =>
      expect(calls.filter((call) => call.name === "scheduleDelete").map((call) => call.args)).toEqual([
        ["o1", false],
        ["o1", false],
        ["o1", true],
      ]),
    );
    // 删除确认框与风险框都必须关闭（课程编辑面板是第一步点开卡片时打开的，不属本次断言范围）
    await waitFor(() => {
      const labels = screen.queryAllByRole("dialog").map((node) => node.getAttribute("aria-label"));
      expect(labels).not.toContain("删除这节课？");
      expect(labels).not.toContain("继续之前请确认");
    });
    expect(await screen.findByText("已从课表删除")).toBeTruthy();
  });
});

describe("教材教案库", () => {
  it("显示教材、章节、教案；打开教案能看到版本记录和历次授课", async () => {
    const { LibraryPage } = await importPage(() => import("@/features/library/library-page"));
    render(<LibraryPage onOpenLesson={() => undefined} />);
    expect(await screen.findByText("三年级上册")).toBeTruthy();
    expectNoDialog();
    expect(screen.queryByText("删除章节 / 课时？")).toBeNull();
    expect(screen.queryByText("删除教材？")).toBeNull();
    fireEvent.click(screen.getByText("三年级上册"));
    expect(await screen.findByText("第八单元 分数的初步认识")).toBeTruthy();
    fireEvent.click(screen.getByText("第八单元 分数的初步认识"));
    expectNoDialog();
    fireEvent.click(await screen.findByText("分数的初步认识"));
    expect(await screen.findByText("版本记录")).toBeTruthy();
    expect(await screen.findByText(/折纸活动用时偏长/)).toBeTruthy();
    // 打开教案编辑器时，“删除这份教案？”不得自动出现
    expect(screen.queryByText("删除这份教案？")).toBeNull();
    expect(names()).not.toContain("lessonDelete");
    // 点删除 → 出现；点取消 → 消失且不删
    fireEvent.click(screen.getByRole("button", { name: /删除这份教案|删除教案/ }));
    expect(await screen.findByText("删除这份教案？")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "取消" }));
    await waitFor(() => expect(screen.queryByText("删除这份教案？")).toBeNull());
    expect(names()).not.toContain("lessonDelete");
    expect(names()).toEqual(expect.arrayContaining(["lessonVersionList", "workflowLessonHistory"]));
  });
});

describe("单节课工作区", () => {
  it("显示课前/课中/课后和上次遗留；保存调 workflowSave", async () => {
    const { LessonWorkspacePage } = await importPage(() => import("@/features/lesson-workspace/lesson-workspace-page"));
    const onBack = vi.fn();
    render(<LessonWorkspacePage occurrenceId="o1" onBack={onBack} onGoLibrary={() => undefined} onGoSchedule={() => undefined} onGoAiSettings={() => undefined} />);
    expect(await screen.findByText(/认识几分之一/)).toBeTruthy();
    expect(screen.getByRole("button", { name: /课中/ })).toBeTruthy();
    expect(screen.getByRole("button", { name: /课后/ })).toBeTruthy();
    expect(names()).toEqual(expect.arrayContaining(["scheduleList", "workflowList", "workflowPrevious", "workflowLessonHistory"]));
  });
});

describe("AI 设置", () => {
  it("列出服务商；测试连接调 aiProviderTest 并显示延迟", async () => {
    const { AiSettingsPage } = await importPage(() => import("@/features/ai/ai-settings-page"));
    render(<AiSettingsPage />);
    expect(await screen.findByText("本地模型")).toBeTruthy();
    expectNoDialog();
    expect(screen.queryByText("删除这个 AI 服务商？")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /测试连接/ }));
    await waitFor(() => expect(names()).toContain("aiProviderTest"));
    expect(await screen.findByText(/318/)).toBeTruthy();
    // 主动点删除 → 确认框出现 → 点右上角关闭 → 不删
    fireEvent.click(screen.getByRole("button", { name: /删除/ }));
    expect(await screen.findByText("删除这个 AI 服务商？")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "关闭" }));
    await waitFor(() => expect(screen.queryByText("删除这个 AI 服务商？")).toBeNull());
    expect(names()).not.toContain("aiProviderDelete");
    expectNoDialog();
  });
});

describe("附件中心", () => {
  it("列表来自 attachment_list；点关联标签并确认后调 attachment_unlink", async () => {
    const { AttachmentsPage } = await importPage(() => import("@/features/attachments/attachments-page"));
    render(<AttachmentsPage />);
    expect(await screen.findByText("课件：分数.pptx")).toBeTruthy();
    expectNoDialog();
    expect(screen.queryByText("解除这条关联？")).toBeNull();
    const link = await screen.findByRole("button", { name: /分数的初步认识/ });
    fireEvent.click(link);
    fireEvent.click(await screen.findByRole("button", { name: "解除关联" }));
    await waitFor(() => expect(names()).toContain("attachmentUnlink"));
    const unlink = calls.find((call) => call.name === "attachmentUnlink");
    expect(unlink!.args[0]).toBe("lk1");
    expect(await screen.findByText(/已解除与/)).toBeTruthy();
  });
});
