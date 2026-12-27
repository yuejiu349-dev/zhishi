import { useEffect, useMemo, useState, type FormEvent } from "react";
import {
  ArrowRightLeft,
  CheckCircle2,
  ClipboardPaste,
  FileCheck2,
  GraduationCap,
  History,
  LoaderCircle,
  Undo2,
  UserRound,
  UsersRound,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { core, CoreCommandError } from "@/lib/commands";
import type {
  ClassRoom,
  Semester,
  Student,
  StudentImportPreview,
  StudentImportResult,
} from "@/types/contracts";

type Props = {
  classes: ClassRoom[];
  semesters: Semester[];
  students: Student[];
  onChanged: () => Promise<void>;
};

export function StudentsPanel({ classes, semesters, students, onChanged }: Props) {
  const activeClasses = classes.filter((item) => item.status === "active");
  const [classId, setClassId] = useState(activeClasses[0]?.id || "");
  const selectedClassId = activeClasses.some((item) => item.id === classId)
    ? classId
    : activeClasses[0]?.id || "";
  const selectedClass = activeClasses.find((item) => item.id === selectedClassId);
  const availableSemesters = semesters.filter(
    (item) => item.academicYearId === selectedClass?.academicYearId,
  );
  const [semesterId, setSemesterId] = useState("");
  const selectedSemesterId = availableSemesters.some((item) => item.id === semesterId)
    ? semesterId
    : availableSemesters.find((item) => item.isCurrent)?.id || availableSemesters[0]?.id || "";
  const [rawText, setRawText] = useState("");
  const [preview, setPreview] = useState<StudentImportPreview | null>(null);
  const [lastResult, setLastResult] = useState<{ opId: string; result: StudentImportResult } | null>(null);
  const [selectedStudentId, setSelectedStudentId] = useState<string | null>(null);
  const [busy, setBusy] = useState<"preview" | "commit" | "undo" | "graduate" | null>(null);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const [message, setMessage] = useState("");

  const visibleStudents = useMemo(
    () => students.filter((student) =>
      student.history.some(
        (item) => item.classId === selectedClassId && item.semesterId === selectedSemesterId,
      ),
    ),
    [students, selectedClassId, selectedSemesterId],
  );
  const selectedStudent = visibleStudents.find((item) => item.id === selectedStudentId) || null;

  useEffect(() => {
    setPreview(null);
    setSelectedStudentId(null);
    setError(null);
  }, [selectedClassId, selectedSemesterId]);

  async function runPreview(event: FormEvent) {
    event.preventDefault();
    setBusy("preview");
    setError(null);
    setMessage("");
    try {
      const result = await core.studentImportPreview(selectedClassId, selectedSemesterId, rawText);
      setPreview(result);
    } catch (cause) {
      setError(asError(cause, "名单预检失败"));
    } finally {
      setBusy(null);
    }
  }

  async function commit() {
    if (!preview || preview.parsed.length === 0) return;
    setBusy("commit");
    setError(null);
    try {
      const opId = crypto.randomUUID();
      const result = await core.studentImportCommit(
        selectedClassId,
        selectedSemesterId,
        preview.parsed,
        opId,
      );
      setLastResult({ opId, result });
      setRawText("");
      setPreview(null);
      setMessage(`导入完成：新建 ${result.created}，更新 ${result.updated}，跳过 ${result.skipped}`);
      await onChanged();
    } catch (cause) {
      setError(asError(cause, "名单导入失败，事务已回滚"));
    } finally {
      setBusy(null);
    }
  }

  async function undo() {
    if (!lastResult) return;
    setBusy("undo");
    setError(null);
    try {
      const result = await core.studentImportUndo(lastResult.opId);
      setLastResult(null);
      setMessage(`已撤销上一批导入，共处理 ${result.undone} 名学生；历史记录仍保留`);
      await onChanged();
    } catch (cause) {
      setError(asError(cause, "撤销失败"));
    } finally {
      setBusy(null);
    }
  }

  async function graduate() {
    if (!selectedClass || !selectedSemesterId || visibleStudents.length === 0) return;
    if (!window.confirm(`确认将 ${selectedClass.name} 在所选学期的 ${visibleStudents.length} 名学生标记为毕业？此操作会写入历史。`)) return;
    setBusy("graduate");
    setError(null);
    try {
      const result = await core.studentGraduate(selectedClassId, selectedSemesterId);
      setMessage(`已记录 ${result.graduated} 名学生的毕业历史`);
      await onChanged();
    } catch (cause) {
      setError(asError(cause, "毕业处理失败"));
    } finally {
      setBusy(null);
    }
  }

  if (activeClasses.length === 0) {
    return (
      <Card className="mt-7 border-dashed">
        <CardContent className="flex items-center gap-3 p-6 text-sm text-muted-foreground">
          <UsersRound className="h-5 w-5" />先创建班级并建立任教或班主任关系，再导入学生。
        </CardContent>
      </Card>
    );
  }

  return (
    <section className="mt-7">
      <div className="mb-4 flex items-end justify-between gap-4">
        <div>
          <h2 className="text-lg font-semibold">学生与班级历史</h2>
          <p className="mt-1 text-xs text-muted-foreground">学生通过历史记录归属班级，不直接挂到教师或固定班级字段</p>
        </div>
        <Badge variant="secondary">T5 · 预览后落库</Badge>
      </div>
      {error ? <PanelError error={error} /> : null}
      {message ? <p className="mb-4 rounded-lg border border-emerald-600/20 bg-emerald-600/5 px-4 py-3 text-xs text-emerald-700 dark:text-emerald-300">{message}</p> : null}

      <div className="grid grid-cols-[minmax(350px,0.9fr)_minmax(480px,1.35fr)] gap-5">
        <div className="space-y-5">
          <Card>
            <CardHeader className="pb-4">
              <CardTitle className="flex items-center gap-2 text-base"><ClipboardPaste className="h-4 w-4 text-primary" />粘贴名单并预检</CardTitle>
              <CardDescription>支持 CSV 或表格文本；仅姓名必填，学号用于识别重复学生</CardDescription>
            </CardHeader>
            <CardContent>
              <form onSubmit={(event) => void runPreview(event)} className="space-y-4">
                <div className="grid grid-cols-2 gap-3">
                  <div>
                    <Label htmlFor="student-class">班级</Label>
                    <select id="student-class" value={selectedClassId} onChange={(event) => setClassId(event.target.value)} className="h-10 w-full rounded-lg border bg-background px-2 text-sm">
                      {activeClasses.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
                    </select>
                  </div>
                  <div>
                    <Label htmlFor="student-semester">学期</Label>
                    <select id="student-semester" value={selectedSemesterId} onChange={(event) => setSemesterId(event.target.value)} className="h-10 w-full rounded-lg border bg-background px-2 text-sm">
                      {availableSemesters.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
                    </select>
                  </div>
                </div>
                <div>
                  <Label htmlFor="student-raw">名单内容</Label>
                  <textarea
                    id="student-raw"
                    value={rawText}
                    onChange={(event) => { setRawText(event.target.value); setPreview(null); }}
                    placeholder={"学号,姓名,性别,出生年份,家长姓名,家长电话,与家长关系,备注\n001,张三,男,2011,,,,"}
                    className="min-h-36 w-full resize-y rounded-lg border bg-background px-3 py-2 font-mono text-xs leading-5 outline-none focus:ring-2 focus:ring-ring/30"
                    required
                  />
                </div>
                <div className="flex items-center justify-between gap-3">
                  <p className="text-[11px] text-muted-foreground">预检不写入数据库</p>
                  <Button type="submit" size="sm" variant="secondary" disabled={busy !== null || !selectedSemesterId || !rawText.trim()}>
                    {busy === "preview" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <FileCheck2 className="h-4 w-4" />}
                    解析并预检
                  </Button>
                </div>
              </form>
            </CardContent>
          </Card>

          {preview ? (
            <Card>
              <CardHeader className="pb-3">
                <CardTitle className="text-base">导入预览</CardTitle>
                <CardDescription>可提交 {preview.parsed.length} 行；无效 {preview.invalid.length} 行；重复提示 {preview.duplicates.length} 条</CardDescription>
              </CardHeader>
              <CardContent>
                <div className="max-h-52 space-y-2 overflow-auto rounded-lg border p-3 text-xs">
                  {preview.parsed.map((row) => <p key={`p-${row.rowNumber}`}><span className="mr-2 text-muted-foreground">第 {row.rowNumber} 行</span>{row.studentNo || "无学号"} · {row.name} · {genderLabel(row.gender)}</p>)}
                  {preview.invalid.map((row) => <p key={`i-${row.rowNumber}`} className="text-destructive">第 {row.rowNumber} 行：{row.reason}</p>)}
                  {preview.duplicates.map((row) => <p key={`d-${row.rowNumber}-${row.disposition}`} className="text-amber-700 dark:text-amber-300">第 {row.rowNumber} 行：{row.reason}</p>)}
                </div>
                <Button className="mt-4 w-full" size="sm" onClick={() => void commit()} disabled={busy !== null || preview.parsed.length === 0}>
                  {busy === "commit" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <CheckCircle2 className="h-4 w-4" />}
                  确认导入 {preview.parsed.length} 行
                </Button>
              </CardContent>
            </Card>
          ) : null}

          {lastResult ? (
            <Card className="border-primary/20 bg-primary/5">
              <CardContent className="flex items-center justify-between gap-3 p-4">
                <p className="text-xs leading-5">上一批：新建 {lastResult.result.created}，更新 {lastResult.result.updated}。未继续编辑前可整批撤销。</p>
                <Button variant="outline" size="sm" onClick={() => void undo()} disabled={busy !== null}>
                  {busy === "undo" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Undo2 className="h-4 w-4" />}撤销
                </Button>
              </CardContent>
            </Card>
          ) : null}
        </div>

        <Card>
          <CardHeader className="pb-3">
            <div className="flex items-center justify-between gap-3">
              <div>
                <CardTitle className="text-base">{selectedClass?.name || "班级"} · 学生名单</CardTitle>
                <CardDescription className="mt-1">包含该班所选学期的历史学生；当前在读状态单独标明</CardDescription>
              </div>
              <Button variant="outline" size="sm" onClick={() => void graduate()} disabled={busy !== null || visibleStudents.length === 0}>
                {busy === "graduate" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <GraduationCap className="h-4 w-4" />}毕业
              </Button>
            </div>
          </CardHeader>
          <CardContent>
            {visibleStudents.length === 0 ? (
              <div className="rounded-lg border border-dashed px-5 py-10 text-center text-sm text-muted-foreground">该班此学期暂无学生记录</div>
            ) : (
              <div className="max-h-[520px] overflow-auto rounded-lg border">
                <table className="w-full text-left text-sm">
                  <thead className="sticky top-0 bg-muted text-xs text-muted-foreground">
                    <tr><th className="px-4 py-3 font-medium">学号 / 姓名</th><th className="px-3 py-3 font-medium">性别</th><th className="px-3 py-3 font-medium">在读状态</th><th className="px-4 py-3 text-right font-medium">操作</th></tr>
                  </thead>
                  <tbody className="divide-y bg-card">
                    {visibleStudents.map((student) => (
                      <tr key={student.id} className={selectedStudentId === student.id ? "bg-primary/5" : ""}>
                        <td className="px-4 py-3"><p className="font-medium">{student.name}</p><p className="mt-0.5 font-mono text-[11px] text-muted-foreground">{student.studentNo || "未填学号"}</p></td>
                        <td className="px-3 py-3 text-xs">{genderLabel(student.gender)}</td>
                        <td className="px-3 py-3"><Badge variant={student.currentClassId ? "success" : "secondary"}>{student.currentClassId ? student.currentClassName : statusLabel(student.enrolledStatus)}</Badge></td>
                        <td className="px-4 py-3 text-right"><Button variant="ghost" size="sm" onClick={() => setSelectedStudentId(student.id)}>详情</Button></td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </CardContent>
        </Card>
      </div>

      {selectedStudent ? (
        <StudentEditor
          key={`${selectedStudent.id}:${selectedStudent.rowVersion}`}
          student={selectedStudent}
          classes={activeClasses}
          semesters={semesters}
          onChanged={async () => { await onChanged(); setMessage("学生信息已保存"); }}
          onMoved={async () => { setSelectedStudentId(null); await onChanged(); setMessage("转班完成，原班级历史已保留"); }}
        />
      ) : null}
    </section>
  );
}

function StudentEditor({ student, classes, semesters, onChanged, onMoved }: {
  student: Student;
  classes: ClassRoom[];
  semesters: Semester[];
  onChanged: () => Promise<void>;
  onMoved: () => Promise<void>;
}) {
  const [name, setName] = useState(student.name);
  const [studentNo, setStudentNo] = useState(student.studentNo || "");
  const [gender, setGender] = useState(student.gender);
  const [birthYear, setBirthYear] = useState(student.birthYear?.toString() || "");
  const [guardianName, setGuardianName] = useState(student.guardianName || "");
  const [guardianPhone, setGuardianPhone] = useState(student.guardianPhone || "");
  const [guardianRelation, setGuardianRelation] = useState(student.guardianRelation || "");
  const [note, setNote] = useState(student.note || "");
  const currentClass = classes.find((item) => item.id === student.currentClassId);
  const targetClasses = classes.filter((item) => item.id !== student.currentClassId && item.academicYearId === currentClass?.academicYearId);
  const [targetClassId, setTargetClassId] = useState(targetClasses[0]?.id || "");
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState<"save" | "move" | null>(null);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const targetSemester = semesters.find((item) => item.academicYearId === currentClass?.academicYearId && item.isCurrent)
    || semesters.find((item) => item.academicYearId === currentClass?.academicYearId);

  async function save(event: FormEvent) {
    event.preventDefault();
    setBusy("save");
    setError(null);
    try {
      await core.studentUpdate({
        id: student.id,
        name,
        studentNo,
        gender,
        birthYear: birthYear ? Number(birthYear) : undefined,
        guardianName,
        guardianPhone,
        guardianRelation,
        note,
      });
      await onChanged();
    } catch (cause) {
      setError(asError(cause, "学生资料保存失败"));
    } finally {
      setBusy(null);
    }
  }

  async function move(event: FormEvent) {
    event.preventDefault();
    if (!targetSemester) return;
    setBusy("move");
    setError(null);
    try {
      await core.studentMove(student.id, targetClassId, targetSemester.id, reason);
      await onMoved();
    } catch (cause) {
      setError(asError(cause, "转班失败"));
    } finally {
      setBusy(null);
    }
  }

  return (
    <Card className="mt-5">
      <CardHeader className="pb-4">
        <CardTitle className="flex items-center gap-2 text-base"><UserRound className="h-4 w-4 text-primary" />{student.name} · 资料与历史</CardTitle>
        <CardDescription>资料修改会递增版本号；转班不覆盖原班级和原学期</CardDescription>
      </CardHeader>
      <CardContent>
        {error ? <PanelError error={error} /> : null}
        <form onSubmit={(event) => void save(event)} className="grid grid-cols-4 gap-4">
          <div><Label>姓名</Label><Input value={name} onChange={(event) => setName(event.target.value)} maxLength={60} required /></div>
          <div><Label>学号</Label><Input value={studentNo} onChange={(event) => setStudentNo(event.target.value)} maxLength={60} /></div>
          <div><Label>性别</Label><select value={gender} onChange={(event) => setGender(event.target.value as Student["gender"])} className="h-10 w-full rounded-lg border bg-background px-2 text-sm"><option value="unknown">未知</option><option value="male">男</option><option value="female">女</option></select></div>
          <div><Label>出生年份</Label><Input type="number" min={1990} max={2035} value={birthYear} onChange={(event) => setBirthYear(event.target.value)} /></div>
          <div><Label>家长姓名</Label><Input value={guardianName} onChange={(event) => setGuardianName(event.target.value)} maxLength={60} /></div>
          <div><Label>家长电话</Label><Input value={guardianPhone} onChange={(event) => setGuardianPhone(event.target.value)} maxLength={60} /></div>
          <div><Label>与家长关系</Label><Input value={guardianRelation} onChange={(event) => setGuardianRelation(event.target.value)} maxLength={60} /></div>
          <div className="flex items-end justify-end"><Button type="submit" size="sm" disabled={busy !== null || !name.trim()}>{busy === "save" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <CheckCircle2 className="h-4 w-4" />}保存资料</Button></div>
          <div className="col-span-4"><Label>备注</Label><textarea value={note} onChange={(event) => setNote(event.target.value)} maxLength={500} className="min-h-20 w-full rounded-lg border bg-background px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-ring/30" /></div>
        </form>

        {student.currentClassId && targetClasses.length > 0 && targetSemester ? (
          <form onSubmit={(event) => void move(event)} className="mt-5 grid grid-cols-[1fr_1fr_2fr_auto] items-end gap-3 rounded-lg border bg-muted/30 p-4">
            <div><Label>从当前班级</Label><p className="mt-2 text-sm">{student.currentClassName}</p></div>
            <div><Label htmlFor="move-target">转入班级</Label><select id="move-target" value={targetClassId} onChange={(event) => setTargetClassId(event.target.value)} className="h-10 w-full rounded-lg border bg-background px-2 text-sm">{targetClasses.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}</select></div>
            <div><Label htmlFor="move-reason">转班原因</Label><Input id="move-reason" value={reason} onChange={(event) => setReason(event.target.value)} minLength={4} maxLength={500} placeholder="例如：学校统一调班" required /></div>
            <Button type="submit" variant="secondary" size="sm" disabled={busy !== null || !targetClassId || reason.trim().length < 4}>{busy === "move" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <ArrowRightLeft className="h-4 w-4" />}转班</Button>
          </form>
        ) : null}

        <div className="mt-6">
          <h3 className="mb-3 flex items-center gap-2 text-sm font-medium"><History className="h-4 w-4" />班级历史</h3>
          <div className="overflow-hidden rounded-lg border">
            <table className="w-full text-left text-xs">
              <thead className="bg-muted/60 text-muted-foreground"><tr><th className="px-4 py-2.5 font-medium">班级 / 学期</th><th className="px-3 py-2.5 font-medium">入学</th><th className="px-3 py-2.5 font-medium">离开</th><th className="px-3 py-2.5 font-medium">原因</th><th className="px-4 py-2.5 font-medium">说明</th></tr></thead>
              <tbody className="divide-y">{student.history.map((item) => <tr key={item.id}><td className="px-4 py-3">{item.className}<p className="mt-1 text-muted-foreground">{item.semesterName}</p></td><td className="px-3 py-3">{item.enrolledOn}</td><td className="px-3 py-3">{item.leftOn || "在读"}</td><td className="px-3 py-3">{reasonLabel(item.reason)}</td><td className="px-4 py-3 text-muted-foreground">{item.note || "—"}</td></tr>)}</tbody>
            </table>
          </div>
        </div>
      </CardContent>
    </Card>
  );
}

function genderLabel(value: Student["gender"]) {
  return value === "male" ? "男" : value === "female" ? "女" : "未知";
}

function statusLabel(value: Student["enrolledStatus"]) {
  return ({ active: "在读", transferred: "转出", graduated: "已毕业", suspended: "休学" })[value];
}

function reasonLabel(value: Student["history"][number]["reason"]) {
  return ({ enroll: "入学", upgrade: "升年级", transfer_in: "转入", transfer_out: "转出", graduate: "毕业", repeat: "留级" })[value];
}

function asError(cause: unknown, fallback: string) {
  return cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", fallback);
}

function PanelError({ error }: { error: CoreCommandError }) {
  return <div role="alert" className="mb-4 rounded-lg border border-destructive/25 bg-destructive/5 px-4 py-3 text-xs text-destructive">{error.message}<span className="ml-2 font-mono opacity-70">{error.code}</span></div>;
}
