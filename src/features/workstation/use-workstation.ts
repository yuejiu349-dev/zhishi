import { useCallback, useEffect, useRef, useState } from "react";
import { core, CoreCommandError } from "@/lib/commands";
import type {
  AcademicYear,
  ClassRole,
  ClassRoom,
  Semester,
  Student,
  Subject,
  Teacher,
  TeachingAssignment,
  Workspace,
} from "@/types/contracts";

type WorkstationData = {
  teacher: Teacher | null;
  years: AcademicYear[];
  semesters: Semester[];
  classes: ClassRoom[];
  workspaces: Workspace[];
  subjects: Subject[];
  teachingAssignments: TeachingAssignment[];
  classRoles: ClassRole[];
  students: Student[];
};

const EMPTY: WorkstationData = {
  teacher: null,
  years: [],
  semesters: [],
  classes: [],
  workspaces: [],
  subjects: [],
  teachingAssignments: [],
  classRoles: [],
  students: [],
};

export function useWorkstation(onTeacherChange?: (teacher: Teacher | null) => void) {
  const [data, setData] = useState<WorkstationData>(EMPTY);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const requestId = useRef(0);

  const reload = useCallback(async () => {
    const id = ++requestId.current;
    setLoading(true);
    setError(null);
    try {
      const teacher = await core.teacherMe();
      const rest = teacher
        ? await Promise.all([
            core.yearList(),
            core.semesterList(),
            core.classList(),
            core.workspaceList(),
            core.subjectList(),
            core.teachingAssignList({ teacherId: teacher.id }),
            core.classRoleList(),
            core.studentList(),
          ])
        : [[], [], [], [], [], [], [], []];
      if (id !== requestId.current) return;
      const next = {
        teacher,
        years: rest[0] as AcademicYear[],
        semesters: rest[1] as Semester[],
        classes: rest[2] as ClassRoom[],
        workspaces: rest[3] as Workspace[],
        subjects: rest[4] as Subject[],
        teachingAssignments: rest[5] as TeachingAssignment[],
        classRoles: rest[6] as ClassRole[],
        students: rest[7] as Student[],
      };
      setData(next);
      onTeacherChange?.(teacher);
    } catch (cause) {
      if (id !== requestId.current) return;
      setError(
        cause instanceof CoreCommandError
          ? cause
          : new CoreCommandError("E_INTERNAL", "无法读取本地工作站数据"),
      );
    } finally {
      if (id === requestId.current) setLoading(false);
    }
  }, [onTeacherChange]);

  useEffect(() => {
    void reload();
    return () => {
      requestId.current += 1;
    };
  }, [reload]);

  return { ...data, loading, error, reload };
}
