import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { core, CoreCommandError } from "@/lib/commands";
import type {
  AcademicYear,
  AdminTaskType,
  ClassRoom,
  Semester,
  Subject,
  Teacher,
  TeachingAssignment,
} from "@/types/contracts";

/**
 * 多个页面共用的基础数据：教师、学科、班级、学期、任教关系、待办类型。
 * 只读；写操作由各页面自己调用命令后再 reload()。
 */
export type CoreData = {
  teacher: Teacher | null;
  years: AcademicYear[];
  semesters: Semester[];
  currentSemester: Semester | null;
  classes: ClassRoom[];
  subjects: Subject[];
  teachingAssignments: TeachingAssignment[];
  taskTypes: AdminTaskType[];
};

const EMPTY: CoreData = {
  teacher: null,
  years: [],
  semesters: [],
  currentSemester: null,
  classes: [],
  subjects: [],
  teachingAssignments: [],
  taskTypes: [],
};

export function useCoreData() {
  const [data, setData] = useState<CoreData>(EMPTY);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const requestId = useRef(0);

  const reload = useCallback(async () => {
    const id = ++requestId.current;
    setLoading(true);
    try {
      const [teacher, years, semesters, classes, subjects, taskTypes] = await Promise.all([
        core.teacherMe(),
        core.yearList(),
        core.semesterList(),
        core.classList(undefined, true),
        core.subjectList(),
        core.adminTypeList(),
      ]);
      const teachingAssignments = teacher ? await core.teachingAssignList({ teacherId: teacher.id }) : [];
      if (id !== requestId.current) return null;
      const next: CoreData = {
        teacher,
        years,
        semesters,
        currentSemester: semesters.find((item) => item.isCurrent) ?? semesters[0] ?? null,
        classes,
        subjects,
        teachingAssignments,
        taskTypes,
      };
      setData(next);
      setError(null);
      return next;
    } catch (cause) {
      if (id !== requestId.current) return null;
      setError(
        cause instanceof CoreCommandError ? cause : new CoreCommandError("E_INTERNAL", "无法读取本地基础数据"),
      );
      return null;
    } finally {
      if (id === requestId.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    void reload();
    return () => {
      requestId.current += 1;
    };
  }, [reload]);

  const subjectName = useCallback(
    (id: string | null | undefined) => (id ? data.subjects.find((item) => item.id === id)?.name ?? id : ""),
    [data.subjects],
  );
  const classRoom = useCallback(
    (id: string | null | undefined) => (id ? data.classes.find((item) => item.id === id) ?? null : null),
    [data.classes],
  );
  const activeClasses = useMemo(() => data.classes.filter((item) => item.status === "active"), [data.classes]);

  /** 本学期我任教的（班级，学科）组合，排课时只从这里选。 */
  const teachingPairs = useMemo(() => {
    if (!data.currentSemester) return [];
    return data.teachingAssignments
      .filter((item) => item.semesterId === data.currentSemester?.id && item.status !== "ended")
      .map((item) => ({ classId: item.classId, subjectId: item.subjectId }));
  }, [data.teachingAssignments, data.currentSemester]);

  return { ...data, activeClasses, loading, error, reload, subjectName, classRoom, teachingPairs };
}
