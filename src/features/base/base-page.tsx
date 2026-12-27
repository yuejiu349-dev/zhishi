import { useCallback, useEffect, useState } from "react";
import { GraduationCap, Plus, Users } from "lucide-react";
import { core } from "@/lib/commands";
import type { Assignment, SchoolClass, Semester, Student, Subject, Teacher } from "@/types/contracts";
import { Button, Card, ErrorBar, Input, Label, OkBar, Select, Textarea, errText, todayStr } from "@/components/ui";

/** 基础数据：教师档案 / 学年学期 / 学科 / 班级 / 任教关系 / 学生 */
export function BaseDataPage({ teacher, onTeacherReady }: { teacher: Teacher | null; onTeacherReady: (t: Teacher) => void }) {
  const [error, setError] = useState<string | null>(null);
  const [ok, setOk] = useState<string | null>(null);
  const [tName, setTName] = useState("");
  const [yearName, setYearName] = useState("2025-2026学年");
  const [semesters, setSemesters] = useState<Semester[]>([]);
  const [subjects, setSubjects] = useState<Subject[]>([]);
  const [subCode, setSubCode] = useState("");
  const [subName, setSubName] = useState("");
  const [classes, setClasses] = useState<SchoolClass[]>([]);
  const [className, setClassName] = useState("");
  const [classGrade, setClassGrade] = useState("");
  const [assignments, setAssignments] = useState<Assignment[]>([]);
  const [aClass, setAClass] = useState("");
  const [aSubject, setASubject] = useState("");
  const [aRole, setARole] = useState("subject");
  const [students, setStudents] = useState<Student[]>([]);
  const [stuClass, setStuClass] = useState("");
  const [stuName, setStuName] = useState("");
  const [importText, setImportText] = useState("");
  const [transferTo, setTransferTo] = useState<Record<string, string>>({});

  const load = useCallback(async () => {
    try {
      setSemesters(await core.semesterList());
      setSubjects(await core.subjectList());
      setClasses(await core.classList());
      setAssignments(await core.assignmentList());
      setStudents(await core.studentList(stuClass || undefined));
    } catch (e) { setError(errText(e, "加载基础数据失败")); }
  }, [stuClass]);

  useEffect(() => { void load(); }, [load]);

  async function createTeacher() {
    if (!tName.trim()) return;
    try {
      const t = await core.teacherCreate(tName.trim());
      onTeacherReady(t);
      setOk("教师档案已建立");
    } catch (e) { setError(errText(e, "建档失败")); }
  }

  async function createYear() {
    try {
      await core.yearCreate(yearName, "2025-09-01", "2026-07-15", "2026-01-20", "2026-02-20");
      setOk("学年与两个学期已创建（日期可在后续版本中细调）");
      await load();
    } catch (e) { setError(errText(e, "创建学年失败")); }
  }

  return (
    <div className="space-y-4">
      <ErrorBar message={error} />
      <OkBar message={ok} />
      <div className="grid gap-4 lg:grid-cols-2">
        <Card className="p-4">
          <div className="mb-3 flex items-center gap-2 font-semibold"><GraduationCap className="h-4 w-4 text-pine" />教师与学年</div>
          {teacher ? (
            <p className="text-sm">当前教师：<span className="font-medium">{teacher.name}</span></p>
          ) : (
            <div className="flex gap-2">
              <Input placeholder="你的姓名，如 王老师" value={tName} onChange={(e) => setTName(e.target.value)} />
              <Button onClick={createTeacher}>建立档案</Button>
            </div>
          )}
          <div className="mt-4 flex gap-2">
            <Input value={yearName} onChange={(e) => setYearName(e.target.value)} />
            <Button variant="ghost" onClick={createYear}>新建学年（含两学期）</Button>
          </div>
          <div className="mt-2 space-y-1">
            {semesters.map((s) => (
              <div key={s.id} className="rounded-md bg-paper px-2 py-1.5 text-sm">{s.name}：{s.startDate} ~ {s.endDate}{s.isCurrent ? "（当前）" : ""}</div>
            ))}
          </div>
          <div className="mt-4 border-t border-line pt-3">
            <Label>学科（不写死，可自建）</Label>
            <div className="flex gap-2">
              <Input placeholder="代码 如 CHEM" value={subCode} onChange={(e) => setSubCode(e.target.value)} className="w-32" />
              <Input placeholder="名称 如 化学" value={subName} onChange={(e) => setSubName(e.target.value)} />
              <Button variant="ghost" onClick={async () => {
                if (!subCode.trim() || !subName.trim()) return;
                try { await core.subjectCreate(subCode.trim(), subName.trim(), "any"); setSubCode(""); setSubName(""); await load(); }
                catch (e) { setError(errText(e, "添加学科失败")); }
              }}><Plus className="h-4 w-4" />添加</Button>
            </div>
            <div className="mt-2 flex flex-wrap gap-1.5">
              {subjects.map((s) => <span key={s.id} className="rounded-full bg-sand px-2 py-0.5 text-xs">{s.name}</span>)}
            </div>
          </div>
        </Card>

        <Card className="p-4">
          <div className="mb-3 flex items-center gap-2 font-semibold"><Users className="h-4 w-4 text-pine" />班级与任教关系</div>
          <div className="flex gap-2">
            <Input placeholder="班级名称，如 初三（2）班" value={className} onChange={(e) => setClassName(e.target.value)} />
            <Input placeholder="年级" value={classGrade} onChange={(e) => setClassGrade(e.target.value)} className="w-24" />
            <Button variant="ghost" onClick={async () => {
              if (!className.trim()) return;
              try { await core.classCreate(className.trim(), classGrade || undefined); setClassName(""); await load(); }
              catch (e) { setError(errText(e, "创建班级失败")); }
            }}>新建班级</Button>
          </div>
          <div className="mt-3 grid grid-cols-3 gap-2">
            <Select value={aClass} onChange={(e) => setAClass(e.target.value)}>
              <option value="">选择班级</option>
              {classes.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
            </Select>
            <Select value={aSubject} onChange={(e) => setASubject(e.target.value)}>
              <option value="">选择学科</option>
              {subjects.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
            </Select>
            <Select value={aRole} onChange={(e) => setARole(e.target.value)}>
              <option value="subject">任教</option>
              <option value="head">班主任</option>
            </Select>
          </div>
          <div className="mt-2 text-right">
            <Button onClick={async () => {
              if (!teacher || !aClass) { setError("先建教师档案并选择班级"); return; }
              try {
                const sem = semesters.find((s) => s.isCurrent);
                await core.assignmentCreate(teacher.id, aClass, aRole === "subject" ? aSubject || undefined : undefined, sem?.id, aRole);
                setOk("任教关系已建立，可去课程表排课");
                await load();
              } catch (e) { setError(errText(e, "建立任教关系失败")); }
            }}>建立关系</Button>
          </div>
          <div className="mt-2 space-y-1">
            {assignments.map((a) => (
              <div key={a.id} className="rounded-md bg-paper px-2 py-1.5 text-sm">{a.className} · {a.role === "head" ? "班主任" : a.subjectName}</div>
            ))}
          </div>
        </Card>
      </div>

      <Card className="p-4">
        <div className="mb-3 flex items-center gap-2 font-semibold"><Users className="h-4 w-4 text-pine" />学生</div>
        <div className="mb-3 flex flex-wrap gap-2">
          <Select value={stuClass} onChange={(e) => setStuClass(e.target.value)}>
            <option value="">全部班级</option>
            {classes.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
          </Select>
          <Input placeholder="单个添加：学生姓名" value={stuName} onChange={(e) => setStuName(e.target.value)} className="w-52" />
          <Button variant="ghost" onClick={async () => {
            if (!stuName.trim() || !stuClass) { setError("先选班级再添加学生"); return; }
            try { await core.studentCreate(stuName.trim(), undefined, undefined, stuClass, todayStr()); setStuName(""); await load(); }
            catch (e) { setError(errText(e, "添加学生失败")); }
          }}>添加学生</Button>
        </div>
        <Label>批量粘贴导入到所选班级（每行：姓名,学号,性别）</Label>
        <Textarea rows={3} value={importText} onChange={(e) => setImportText(e.target.value)} placeholder={"李明,001,男\n王芳,002,女"} />
        <div className="mt-2 text-right">
          <Button variant="ghost" onClick={async () => {
            if (!stuClass) { setError("先在上方选择目标班级"); return; }
            try {
              const r = await core.studentImportPaste(stuClass, importText, todayStr());
              setOk(`导入成功 ${r.imported} 人${r.errors.length ? `，失败：${r.errors.join("；")}` : ""}`);
              await load();
            } catch (e) { setError(errText(e, "导入失败")); }
          }}>导入名单</Button>
        </div>
        <div className="mt-3 space-y-1.5">
          {students.map((s) => (
            <div key={s.id} className="flex items-center gap-2 rounded-md border border-line bg-white px-3 py-2 text-sm">
              <span className="font-medium">{s.name}</span>
              <span className="text-muted">{s.studentNo ?? ""} {s.gender ?? ""}</span>
              <span className="text-muted">现属：{classes.find((c) => c.id === s.currentClassId)?.name ?? "未分班"}</span>
              <span className="ml-auto flex items-center gap-2">
                <Select value={transferTo[s.id] ?? ""} onChange={(e) => setTransferTo({ ...transferTo, [s.id]: e.target.value })}>
                  <option value="">转到…</option>
                  {classes.filter((c) => c.id !== s.currentClassId).map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
                </Select>
                <button className="text-xs text-pine hover:underline" onClick={async () => {
                  const to = transferTo[s.id];
                  if (!to) return;
                  try { await core.studentTransfer(s.id, to, todayStr(), "教师操作转班"); setOk(`${s.name} 已转班，历史记录保留`); await load(); }
                  catch (e) { setError(errText(e, "转班失败")); }
                }}>确认转班</button>
              </span>
            </div>
          ))}
          {students.length === 0 && <p className="text-sm text-muted">暂无学生。</p>}
        </div>
      </Card>
    </div>
  );
}
