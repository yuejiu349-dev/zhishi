import { useCallback, useEffect, useState, type FormEvent } from "react";
import { FileWarning, Files, FolderOpen, Link2, LoaderCircle, Save, Unlink, Upload } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ConfirmDialog, Notice, asErrorText } from "@/components/ui/modal";
import { core } from "@/lib/commands";
import { formatTime } from "@/lib/dates";
import type { AttachmentLibraryItem, AttachmentLinkType, Lesson } from "@/types/contracts";

const LINK_TYPES: { value: AttachmentLinkType; label: string }[] = [
  { value: "lesson", label: "教案" },
  { value: "material", label: "教学资源" },
  { value: "admin_task", label: "行政事务" },
  { value: "student", label: "学生档案" },
  { value: "other", label: "其他" },
];

const LINK_TYPE_LABEL: Record<string, string> = Object.fromEntries(
  LINK_TYPES.map((item) => [item.value, item.label]),
);

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

type Filter = { linkType: AttachmentLinkType; targetId: string };

export function AttachmentsPage() {
  const [sourcePath, setSourcePath] = useState("");
  const [fileName, setFileName] = useState("");
  const [library, setLibrary] = useState<AttachmentLibraryItem[]>([]);
  const [lessons, setLessons] = useState<Lesson[]>([]);
  const [filter, setFilter] = useState<Filter>({ linkType: "lesson", targetId: "" });
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [pendingUnlink, setPendingUnlink] = useState<{ attachmentId: string; linkId: string; label: string } | null>(null);

  const reload = useCallback(async () => {
    setLibrary(await core.attachmentList());
  }, []);

  useEffect(() => {
    void reload().catch((cause) => setError(asErrorText(cause, "附件库读取失败")));
    core.lessonList({}).then(setLessons).catch(() => setLessons([]));
  }, [reload]);

  async function run(key: string, action: () => Promise<string | void>) {
    setBusy(key);
    setError(null);
    setMessage(null);
    try {
      const text = await action();
      if (text) setMessage(text);
      await reload();
    } catch (cause) {
      setError(asErrorText(cause, "操作失败"));
    } finally {
      setBusy(null);
    }
  }

  async function importByPath(path: string) {
    const imported = await core.attachmentImport(path, fileName.trim() || undefined);
    setSourcePath("");
    setFileName("");
    return `已导入《${imported.fileName}》（${formatBytes(imported.sizeBytes)}）${imported.deduplicated ? "，内容重复，已复用库里已有的那份" : ""}`;
  }

  function importAttachment(event: FormEvent) {
    event.preventDefault();
    void run("import", () => importByPath(sourcePath.trim()));
  }

  /** 弹出系统文件选择框；选中后直接导入，取消则保留已填内容、不做任何提示。 */
  function pickAndImport() {
    void run("pick", async () => {
      const picked = await core.dialogPickFile("选择要导入的文件");
      if (picked.path === null) return "";
      setBusy("import");
      return importByPath(picked.path);
    });
  }

  function link(attachmentId: string) {
    const targetId = filter.targetId.trim();
    if (!targetId) {
      setError("请先选择要挂到的教案，或填写目标 ID");
      return;
    }
    void run("link", async () => {
      await core.attachmentLink(attachmentId, filter.linkType, targetId);
      return "已挂载";
    });
  }

  function unlink() {
    if (!pendingUnlink) return;
    const target = pendingUnlink;
    void run("unlink", async () => {
      const result = await core.attachmentUnlink(target.linkId);
      setPendingUnlink(null);
      return result.removed ? `已解除与「${target.label}」的关联，附件本身还在附件库里` : "这条关联已经不存在了";
    });
  }

  function exportAttachment(attachment: { id: string; fileName: string }) {
    void run(`export-${attachment.id}`, async () => {
      const picked = await core.dialogPickSave("选择保存位置", attachment.fileName);
      if (picked.path === null) return "";
      const result = await core.attachmentExport(attachment.id, picked.path);
      return `已导出到 ${result.path}（SHA-256 与库内一致）`;
    });
  }

  const linked = filter.targetId.trim()
    ? library.filter((item) => item.links.some((link) => link.linkType === filter.linkType && link.targetId === filter.targetId.trim()))
    : [];

  return (
    <div className="animate-enter mx-auto max-w-[1240px] px-7 py-8">
      <section className="flex items-end justify-between gap-6">
        <div>
          <h1 className="text-[28px] font-semibold tracking-tight">附件中心</h1>
          <p className="mt-2 text-sm leading-6 text-muted-foreground">
            附件加密保存在本机，列表来自数据库，关掉软件再打开仍然在。同一份文件重复导入只存一份。
          </p>
        </div>
        <Badge variant="outline">附件库 {library.length} 份</Badge>
      </section>

      <Notice error={error} message={message} />

      <div className="mt-6 grid grid-cols-[minmax(340px,1fr)_minmax(420px,1.4fr)] gap-5">
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2"><Upload className="h-4 w-4" /> 导入附件</CardTitle>
            <CardDescription>点「选择文件」直接添加，或填写本机文件完整路径</CardDescription>
          </CardHeader>
          <CardContent>
            <form onSubmit={importAttachment} className="space-y-3">
              <div className="space-y-1">
                <Label htmlFor="att-path">文件完整路径</Label>
                <div className="flex gap-2">
                  <Input
                    id="att-path"
                    value={sourcePath}
                    onChange={(event) => setSourcePath(event.target.value)}
                    placeholder="例：D:\资料\课件.pptx"
                    className="min-w-0 flex-1"
                  />
                  <Button type="button" variant="outline" className="shrink-0" onClick={() => pickAndImport()} disabled={busy !== null}>
                    {busy === "pick" ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <FolderOpen className="h-4 w-4" />}
                    选择文件
                  </Button>
                </div>
              </div>
              <div className="space-y-1">
                <Label htmlFor="att-name">显示名（可选，默认取文件名）</Label>
                <Input id="att-name" value={fileName} onChange={(event) => setFileName(event.target.value)} placeholder="课件：氧气的制取" />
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
            <CardTitle className="flex items-center gap-2"><Link2 className="h-4 w-4" /> 挂载到业务对象</CardTitle>
            <CardDescription>选好类型和目标后，在下方附件库里对任意附件点「挂载」</CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-1">
                <Label htmlFor="att-link-type">挂载类型</Label>
                <select
                  id="att-link-type"
                  value={filter.linkType}
                  onChange={(event) => setFilter({ linkType: event.target.value as AttachmentLinkType, targetId: "" })}
                  className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                >
                  {LINK_TYPES.map((item) => (
                    <option key={item.value} value={item.value}>{item.label}</option>
                  ))}
                </select>
              </div>
              <div className="space-y-1">
                <Label htmlFor="att-link-id">{filter.linkType === "lesson" ? "挂到哪份教案" : "目标 ID"}</Label>
                {filter.linkType === "lesson" ? (
                  <select
                    id="att-link-id"
                    value={filter.targetId}
                    onChange={(event) => setFilter({ ...filter, targetId: event.target.value })}
                    className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm"
                  >
                    <option value="">选择教案</option>
                    {lessons.map((item) => (
                      <option key={item.id} value={item.id}>{item.title}</option>
                    ))}
                  </select>
                ) : (
                  <Input id="att-link-id" value={filter.targetId} onChange={(event) => setFilter({ ...filter, targetId: event.target.value })} placeholder="例：任务 ID" />
                )}
              </div>
            </div>
            <Button variant="outline" onClick={() => setFilter({ ...filter })} disabled={!filter.targetId.trim()}>
              <Files className="h-4 w-4" /> 查看该对象下的附件
            </Button>
            <div className="space-y-2">
              {linked.length === 0 ? (
                <p className="text-sm text-muted-foreground">{filter.targetId.trim() ? "该对象下还没有挂载附件。" : "选好类型和目标后可查看它下的附件。"}</p>
              ) : (
                linked.map((item) => (
                  <div key={item.id} className="flex items-center justify-between rounded-lg border border-border px-3 py-2">
                    <div className="min-w-0">
                      <div className="truncate text-sm font-medium">{item.fileName}</div>
                      <div className="text-xs text-muted-foreground">{formatBytes(item.sizeBytes)} · {formatTime(item.createdAt)}</div>
                    </div>
                    <Button size="sm" variant="ghost" onClick={() => setPendingUnlink({ attachmentId: item.id, linkId: item.links.find((link) => link.linkType === filter.linkType && link.targetId === filter.targetId.trim())!.linkId, label: item.fileName })} disabled={busy !== null}>
                      <Unlink className="h-4 w-4" /> 解除关联
                    </Button>
                  </div>
                ))
              )}
            </div>
          </CardContent>
        </Card>
      </div>

      <section className="mt-7">
        <div className="mb-3 flex items-end justify-between">
          <h2 className="text-lg font-semibold">附件库</h2>
          <span className="text-xs text-muted-foreground">按导入时间倒序 · 名称、大小、导入时间、挂载位置</span>
        </div>
        {library.length === 0 ? (
          <div className="rounded-lg border border-dashed border-border px-4 py-8 text-center text-sm text-muted-foreground">
            <FileWarning className="mx-auto mb-2 h-5 w-5" />
            附件库是空的。左上角导入文件后会出现在这里。
          </div>
        ) : (
          <div className="space-y-2">
            {library.map((item) => (
              <div key={item.id} className="flex flex-wrap items-center gap-3 rounded-lg border border-border px-3 py-2">
                <div className="min-w-[220px] flex-1">
                  <div className="truncate text-sm font-medium">{item.fileName}</div>
                  <div className="font-mono text-xs text-muted-foreground" title={item.sha256}>SHA-256 {item.sha256.slice(0, 16)}…</div>
                </div>
                <span className="text-xs text-muted-foreground">{formatBytes(item.sizeBytes)}</span>
                <span className="text-xs text-muted-foreground">{formatTime(item.createdAt)}</span>
                <div className="flex min-w-[200px] flex-1 flex-wrap gap-1">
                  {item.links.length === 0 ? (
                    <span className="text-xs text-muted-foreground">未挂载</span>
                  ) : (
                    item.links.map((link) => (
                      <button
                        key={link.linkId}
                        type="button"
                        title="点一下解除这条关联"
                        onClick={() => setPendingUnlink({ attachmentId: item.id, linkId: link.linkId, label: `${LINK_TYPE_LABEL[link.linkType] ?? link.linkType}：${link.targetLabel ?? link.targetId}` })}
                        className="rounded-md border border-border bg-secondary/60 px-2 py-0.5 text-xs hover:border-destructive"
                      >
                        {LINK_TYPE_LABEL[link.linkType] ?? link.linkType}：{link.targetLabel ?? link.targetId}
                      </button>
                    ))
                  )}
                </div>
                <Button size="sm" variant="outline" onClick={() => link(item.id)} disabled={busy !== null || !filter.targetId.trim()}>
                  <Link2 className="h-3.5 w-3.5" /> 挂载
                </Button>
                <Button size="sm" variant="ghost" onClick={() => exportAttachment(item)} disabled={busy !== null} aria-label="导出">
                  {busy === `export-${item.id}` ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Save className="h-4 w-4" />}
                  导出
                </Button>
              </div>
            ))}
          </div>
        )}
      </section>

      <ConfirmDialog
        open={pendingUnlink !== null}
        title="解除这条关联？"
        message={pendingUnlink ? <>附件与「{pendingUnlink.label}」不再关联。文件本身仍保留在附件库里，可以再挂到别处。</> : null}
        confirmLabel="解除关联" busy={busy === "unlink"}
        onConfirm={unlink} onCancel={() => setPendingUnlink(null)}
      />
    </div>
  );
}
