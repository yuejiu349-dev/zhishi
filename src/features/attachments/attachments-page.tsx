import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  Download,
  FileWarning,
  Files,
  FolderOpen,
  Link2,
  LoaderCircle,
  RefreshCw,
  Unlink,
  Upload,
} from "lucide-react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { core, CoreCommandError } from "@/lib/commands";
import type { Attachment, AttachmentLinkType } from "@/types/contracts";

const LINK_TYPES: { value: AttachmentLinkType; label: string }[] = [
  { value: "lesson", label: "教案" },
  { value: "lesson_version", label: "教案版本" },
  { value: "material", label: "教学资源" },
  { value: "student", label: "学生档案" },
  { value: "admin_task", label: "行政事务" },
  { value: "other", label: "其他" },
];

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toUpperCase() : "未知格式";
}

export function AttachmentsPage() {
  const [sourcePath, setSourcePath] = useState("");
  const [fileName, setFileName] = useState("");
  const [picked, setPicked] = useState<{ name: string; ext: string } | null>(null);
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [linkType, setLinkType] = useState<AttachmentLinkType>("lesson");
  const [linkTargetId, setLinkTargetId] = useState("");
  const [linked, setLinked] = useState<Attachment[]>([]);
  const [busy, setBusy] = useState<"import" | "pick" | "link" | "unlink" | "list" | "export" | "refresh" | null>(null);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const [message, setMessage] = useState("");

  /// 附件库全量列表：以后端库为准（attachment_list），重启后仍可见全部附件。
  const refreshLibrary = useCallback(async () => {
    setAttachments(await core.attachmentList());
  }, []);

  const refreshLinked = useCallback(async () => {
    if (linkTargetId.trim()) {
      setLinked(await core.attachmentLinkedList(linkType, linkTargetId.trim()));
    } else {
      setLinked([]);
    }
  }, [linkType, linkTargetId]);

  useEffect(() => {
    let cancelled = false;
    core
      .attachmentList()
      .then((rows) => {
        if (!cancelled) setAttachments(rows);
      })
      .catch((cause) => {
        if (!cancelled) setError(asError(cause, "读取附件库失败"));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  /// 选择文件：系统文件对话框选文件后回填路径并展示名称/格式；
  /// 取消选择时保留已填路径不变；导入仍走原 attachment_import 命令。
  async function pickFile() {
    setBusy("pick");
    setError(null);
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        title: "选择要导入的文件",
      });
      if (typeof selected === "string" && selected) {
        const name = baseName(selected);
        setSourcePath(selected);
        setPicked({ name, ext: extensionOf(name) });
        if (!fileName.trim()) setFileName(name);
      }
      // selected 为 null = 用户取消：不改动现有路径与显示名。
    } catch (cause) {
      setError(
        new CoreCommandError(
          "E_INTERNAL",
          `打开文件选择对话框失败：${cause instanceof Error ? cause.message : "未知错误"}`,
        ),
      );
    } finally {
      setBusy(null);
    }
  }

  async function importAttachment(event: FormEvent) {
    event.preventDefault();
    setBusy("import");
    setError(null);
    setMessage("");
    try {
      const imported = await core.attachmentImport(
        sourcePath.trim(),
        fileName.trim() || undefined,
      );
      setMessage(
        `已导入《${imported.fileName}》（${extensionOf(imported.fileName)} · ${formatBytes(imported.sizeBytes)}）${
          imported.deduplicated ? "，内容重复已去重" : ""
        }`,
      );
      setSourcePath("");
      setFileName("");
      setPicked(null);
      await refreshLibrary();
    } catch (cause) {
      setError(asError(cause, "附件导入失败，请检查文件路径是否正确"));
    } finally {
      setBusy(null);
    }
  }

  async function linkAttachment(attachmentId: string) {
    if (!linkTargetId.trim()) {
      setError(new CoreCommandError("E_VALIDATION", "请先填写要挂载的目标实体 ID"));
      return;
    }
    setBusy("link");
    setError(null);
    try {
      await core.attachmentLink(attachmentId, linkType, linkTargetId.trim());
      setMessage("附件已挂载到目标");
      await refreshLinked();
    } catch (cause) {
      setError(asError(cause, "挂载失败"));
    } finally {
      setBusy(null);
    }
  }

  /// 解除挂载：用后端返回的关联行 ID 调 attachment_unlink，再以库为准刷新。
  async function unlinkAttachment(item: Attachment) {
    if (!item.linkId) {
      setError(new CoreCommandError("E_VALIDATION", "该条目缺少关联 ID，请先刷新挂载列表"));
      return;
    }
    setBusy("unlink");
    setError(null);
    try {
      await core.attachmentUnlink(item.linkId);
      setMessage(`已解除《${item.fileName}》的挂载`);
      await refreshLinked();
    } catch (cause) {
      setError(asError(cause, "解除挂载失败"));
    } finally {
      setBusy(null);
    }
  }

  async function listLinked() {
    setBusy("list");
    setError(null);
    setMessage("");
    try {
      await refreshLinked();
      setMessage("已刷新挂载列表");
    } catch (cause) {
      setError(asError(cause, "读取挂载列表失败"));
    } finally {
      setBusy(null);
    }
  }

  async function reloadLibrary() {
    setBusy("refresh");
    setError(null);
    try {
      await refreshLibrary();
      setMessage("已从附件库重新读取全部附件");
    } catch (cause) {
      setError(asError(cause, "读取附件库失败"));
    } finally {
      setBusy(null);
    }
  }

  /// 导出：先弹系统保存对话框选位置，取消则不导出；确认后走原 attachment_export。
  async function exportAttachment(attachment: Attachment) {
    setError(null);
    let targetPath: string | null = null;
    try {
      targetPath = await save({
        title: "导出附件到",
        defaultPath: attachment.fileName,
      });
    } catch (cause) {
      setError(
        new CoreCommandError(
          "E_INTERNAL",
          `打开保存对话框失败：${cause instanceof Error ? cause.message : "未知错误"}`,
        ),
      );
      return;
    }
    if (!targetPath) return; // 用户取消导出：不做任何写入。
    setBusy("export");
    try {
      const result = await core.attachmentExport(attachment.id, targetPath);
      setMessage(`已导出到 ${result.path}（SHA-256 与库内一致）`);
    } catch (cause) {
      setError(asError(cause, "导出失败"));
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="animate-enter mx-auto max-w-[1240px] px-7 py-8">
      <section className="flex items-end justify-between gap-6">
        <div>
          <Badge variant="secondary" className="mb-3">MVP 0.1 · T7</Badge>
          <h1 className="text-[28px] font-semibold tracking-tight">附件中心</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            附件以内容寻址（SHA-256）加密落盘，重复内容自动去重；挂载关系独立于附件本体。
          </p>
        </div>
        <Badge variant="outline">附件库共 {attachments.length} 份</Badge>
      </section>

      {error ? (
        <div className="mt-5 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm text-destructive">
          [{error.code}] {error.message}
        </div>
      ) : null}
      {message ? (
        <div className="mt-5 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-700">
          {message}
        </div>
      ) : null}

      <div className="mt-6 grid grid-cols-[minmax(340px,1fr)_minmax(420px,1.4fr)] gap-5">
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <Upload className="h-4 w-4" /> 导入附件
            </CardTitle>
            <CardDescription>
              点「选择文件」从系统对话框挑选，或直接填写本机文件完整路径；AES-256-GCM 加密后进入附件库
            </CardDescription>
          </CardHeader>
          <CardContent>
            <form onSubmit={importAttachment} className="space-y-3">
              <div className="space-y-1">
                <Label htmlFor="att-path">文件完整路径</Label>
                <div className="flex gap-2">
                  <Input
                    id="att-path"
                    value={sourcePath}
                    onChange={(event) => {
                      setSourcePath(event.target.value);
                      setPicked(null);
                    }}
                    placeholder="例：D:\资料\课件.pptx"
                    required
                  />
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => void pickFile()}
                    disabled={busy !== null}
                    className="shrink-0"
                  >
                    {busy === "pick" ? (
                      <LoaderCircle className="h-4 w-4 animate-spin" />
                    ) : (
                      <FolderOpen className="h-4 w-4" />
                    )}
                    选择文件
                  </Button>
                </div>
                {picked ? (
                  <p className="text-xs text-muted-foreground">
                    已选择：{picked.name} · 格式 {picked.ext}（大小将在导入后由库内记录显示）
                  </p>
                ) : null}
              </div>
              <div className="space-y-1">
                <Label htmlFor="att-name">显示名（可选，默认取文件名）</Label>
                <Input
                  id="att-name"
                  value={fileName}
                  onChange={(event) => setFileName(event.target.value)}
                  placeholder="课件：氧气的制取"
                />
              </div>
              <Button type="submit" disabled={busy !== null || !sourcePath.trim()}>
                {busy === "import" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
                加密导入
              </Button>
            </form>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <Link2 className="h-4 w-4" /> 挂载到业务实体
            </CardTitle>
            <CardDescription>
              选择类型并填目标 ID（如教案 ID），再对下方附件点「挂载」；解挂走后端命令并以库为准刷新
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-1">
                <Label htmlFor="att-link-type">挂载类型</Label>
                <select
                  id="att-link-type"
                  value={linkType}
                  onChange={(event) => setLinkType(event.target.value as AttachmentLinkType)}
                  className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                >
                  {LINK_TYPES.map((item) => (
                    <option key={item.value} value={item.value}>
                      {item.label}
                    </option>
                  ))}
                </select>
              </div>
              <div className="space-y-1">
                <Label htmlFor="att-link-id">目标实体 ID</Label>
                <Input
                  id="att-link-id"
                  value={linkTargetId}
                  onChange={(event) => setLinkTargetId(event.target.value)}
                  placeholder="lesson-…"
                />
              </div>
            </div>
            <Button variant="outline" onClick={() => void listLinked()} disabled={busy !== null || !linkTargetId.trim()}>
              {busy === "list" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Files className="h-4 w-4" />}
              读取该目标的挂载列表
            </Button>

            <div className="space-y-2">
              {linked.length === 0 ? (
                <p className="text-sm text-muted-foreground">
                  {linkTargetId.trim() ? "该目标暂无挂载附件。" : "填写目标 ID 后可读取挂载列表。"}
                </p>
              ) : (
                linked.map((item) => (
                  <div key={item.linkId ?? item.id} className="flex items-center justify-between rounded-lg border border-border px-3 py-2">
                    <div className="min-w-0">
                      <div className="truncate text-sm font-medium">{item.fileName}</div>
                      <div className="text-xs text-muted-foreground">
                        {formatBytes(item.sizeBytes)} · {item.createdAt.slice(0, 10)}
                      </div>
                    </div>
                    <div className="flex gap-2">
                      <Button size="sm" variant="outline" onClick={() => void exportAttachment(item)} disabled={busy !== null}>
                        {busy === "export" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Download className="h-4 w-4" />}
                        导出
                      </Button>
                      <Button size="sm" variant="ghost" onClick={() => void unlinkAttachment(item)} disabled={busy !== null}>
                        {busy === "unlink" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Unlink className="h-4 w-4" />}
                        解挂
                      </Button>
                    </div>
                  </div>
                ))
              )}
            </div>
          </CardContent>
        </Card>
      </div>

      <section className="mt-7">
        <div className="mb-3 flex items-end justify-between">
          <h2 className="text-lg font-semibold">附件库（全部）</h2>
          <Button size="sm" variant="outline" onClick={() => void reloadLibrary()} disabled={busy !== null}>
            {busy === "refresh" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <RefreshCw className="h-4 w-4" />}
            刷新
          </Button>
        </div>
        {attachments.length === 0 ? (
          <div className="rounded-lg border border-dashed border-border px-4 py-8 text-center text-sm text-muted-foreground">
            <FileWarning className="mx-auto mb-2 h-5 w-5" />
            附件库还是空的。用上方「选择文件」导入第一份附件。
          </div>
        ) : (
          <div className="space-y-2">
            {attachments.map((item) => (
              <div key={item.id} className="flex items-center justify-between rounded-lg border border-border px-3 py-2">
                <div className="min-w-0">
                  <div className="truncate text-sm font-medium">{item.fileName}</div>
                  <div className="font-mono text-xs text-muted-foreground">{item.sha256.slice(0, 16)}…</div>
                </div>
                <div className="flex items-center gap-2">
                  {item.deduplicated ? <Badge variant="secondary">去重</Badge> : null}
                  <span className="text-xs text-muted-foreground">{formatBytes(item.sizeBytes)}</span>
                  <Button size="sm" variant="outline" onClick={() => void linkAttachment(item.id)} disabled={busy !== null || !linkTargetId.trim()}>
                    挂载
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => void exportAttachment(item)} disabled={busy !== null}>
                    <Download className="h-4 w-4" />
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}

function asError(cause: unknown, fallback: string): CoreCommandError {
  return cause instanceof CoreCommandError
    ? cause
    : new CoreCommandError("E_INTERNAL", fallback);
}
