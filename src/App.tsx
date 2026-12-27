import { useCallback, useEffect, useState } from "react";
import { AppShell, type PageId } from "@/components/layout/app-shell";
import { AiSettingsPage } from "@/features/ai/ai-settings-page";
import { AttachmentsPage } from "@/features/attachments/attachments-page";
import { LibraryPage } from "@/features/library/library-page";
import { LessonWorkspacePage } from "@/features/lesson-workspace/lesson-workspace-page";
import { SchedulePage } from "@/features/schedule/schedule-page";
import { SecurityPage } from "@/features/security/security-page";
import { SystemPage } from "@/features/system/system-page";
import { TodayPage } from "@/features/today/today-page";
import { WorkstationPage } from "@/features/workstation/workstation-page";
import { AdminPage, GrowthPage, OpenLessonPage } from "@/features/workspace/workspace-pages";
import { core } from "@/lib/commands";
import type { Subject, Teacher } from "@/types/contracts";

type Theme = "light" | "dark";

function initialTheme(): Theme {
  const saved = window.localStorage.getItem("zhishi-theme");
  if (saved === "light" || saved === "dark") return saved;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export default function App() {
  const [theme, setTheme] = useState<Theme>(initialTheme);
  const [page, setPage] = useState<PageId>("today");
  const [lessonOccurrenceId, setLessonOccurrenceId] = useState<string | null>(null);
  const [teacherName, setTeacherName] = useState<string | null>(null);
  const [subjects, setSubjects] = useState<Subject[]>([]);
  const onTeacherChange = useCallback((teacher: Teacher | null) => {
    setTeacherName(teacher?.name || null);
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    window.localStorage.setItem("zhishi-theme", theme);
  }, [theme]);

  useEffect(() => {
    // 公开课等页面的学科下拉统一取数据库里的学科表，不再在页面里写死。
    core.subjectList().then(setSubjects).catch(() => setSubjects([]));
  }, []);

  const openLesson = useCallback((occurrenceId: string) => {
    setLessonOccurrenceId(occurrenceId);
    setPage("lesson");
  }, []);
  const go = useCallback((target: Exclude<PageId, "lesson">) => setPage(target), []);

  return (
    <AppShell
      theme={theme}
      onToggleTheme={() => setTheme((current) => (current === "light" ? "dark" : "light"))}
      activePage={page}
      onNavigate={setPage}
      teacherName={teacherName}
    >
      {page === "today" ? (
        <TodayPage onOpenLesson={openLesson} />
      ) : page === "schedule" ? (
        <SchedulePage onOpenLesson={openLesson} />
      ) : page === "library" ? (
        <LibraryPage onOpenLesson={openLesson} />
      ) : page === "lesson" && lessonOccurrenceId ? (
        <LessonWorkspacePage
          key={lessonOccurrenceId}
          occurrenceId={lessonOccurrenceId}
          onBack={() => setPage("today")}
          onGoLibrary={() => go("library")}
          onGoSchedule={() => go("schedule")}
          onGoAiSettings={() => go("ai")}
        />
      ) : page === "ai" ? (
        <AiSettingsPage />
      ) : page === "workstation" ? (
        <WorkstationPage onTeacherChange={onTeacherChange} />
      ) : page === "attachments" ? (
        <AttachmentsPage />
      ) : page === "admin" ? (
        <AdminPage />
      ) : page === "openlesson" ? (
        <OpenLessonPage subjects={subjects} />
      ) : page === "growth" ? (
        <GrowthPage />
      ) : page === "security" ? (
        <SecurityPage />
      ) : page === "lesson" ? (
        <TodayPage onOpenLesson={openLesson} />
      ) : (
        <SystemPage />
      )}
    </AppShell>
  );
}
