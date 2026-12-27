import { useCallback, useEffect, useState } from "react";
import { AppShell, type PageId } from "@/components/layout/app-shell";
import { AttachmentsPage } from "@/features/attachments/attachments-page";
import { SecurityPage } from "@/features/security/security-page";
import { SystemPage } from "@/features/system/system-page";
import { SchedulePage } from "@/features/schedule/schedule-page";
import { TodayPage } from "@/features/today/today-page";
import { WorkstationPage } from "@/features/workstation/workstation-page";
import { AdminPage, GrowthPage, OpenLessonPage } from "@/features/workspace/workspace-pages";
import type { Teacher } from "@/types/contracts";

type Theme = "light" | "dark";

function initialTheme(): Theme {
  const saved = window.localStorage.getItem("zhishi-theme");
  if (saved === "light" || saved === "dark") return saved;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export default function App() {
  const [theme, setTheme] = useState<Theme>(initialTheme);
  const [page, setPage] = useState<PageId>("today");
  const [focusSessionId, setFocusSessionId] = useState<string | null>(null);
  const [teacherName, setTeacherName] = useState<string | null>(null);
  const onTeacherChange = useCallback((teacher: Teacher | null) => {
    setTeacherName(teacher?.name || null);
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    window.localStorage.setItem("zhishi-theme", theme);
  }, [theme]);

  return (
    <AppShell
      theme={theme}
      onToggleTheme={() => setTheme((current) => (current === "light" ? "dark" : "light"))}
      activePage={page}
      onNavigate={setPage}
      teacherName={teacherName}
    >
      {page === "today" ? (
        <TodayPage
          onOpenSession={(sessionId) => {
            setFocusSessionId(sessionId);
            setPage("schedule");
          }}
          onNavigate={setPage}
        />
      ) : page === "schedule" ? (
        <SchedulePage
          focusSessionId={focusSessionId}
          onFocusHandled={() => setFocusSessionId(null)}
        />
      ) : page === "workstation" ? (
        <WorkstationPage onTeacherChange={onTeacherChange} />
      ) : page === "attachments" ? (
        <AttachmentsPage />
      ) : page === "admin" ? (
        <AdminPage />
      ) : page === "openlesson" ? (
        <OpenLessonPage
          subjects={[
            { id: "sub_chem", code: "CHEM", name: "化学", stage: "junior" },
            { id: "sub_phys", code: "PHYS", name: "物理", stage: "junior" },
            { id: "sub_math", code: "MATH", name: "数学", stage: "any" },
            { id: "sub_chinese", code: "CHN", name: "语文", stage: "any" },
            { id: "sub_english", code: "ENG", name: "英语", stage: "any" },
            { id: "sub_bio", code: "BIO", name: "生物", stage: "junior" },
          ]}
        />
      ) : page === "growth" ? (
        <GrowthPage />
      ) : page === "security" ? (
        <SecurityPage />
      ) : (
        <SystemPage />
      )}
    </AppShell>
  );
}
