import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Textarea,
} from "@eunomia/ui";
import { AlertTriangle, FileKey, Upload } from "lucide-react";
import { customInstance } from "shared/src/data/orval-mutator";

/** What `GET /keystore/identity/certificate` answers. */
export type CertificateInfo = {
  subject: string;
  issuer: string;
  notBefore: string | null;
  notAfter: string | null;
  fingerprint: string;
  organizationIdentifier: string | null;
  selfSigned: boolean;
  isTest: boolean;
  testKept: boolean;
};

const URL = "/v1/keystore/identity/certificate";

/** The certificate in use; `null` when it cannot be read (no root, or no keystore). */
export function useCertificate() {
  const [info, setInfo] = useState<CertificateInfo | null>(null);
  const reload = useCallback(async () => {
    try {
      const res = await customInstance<{ status: number; data: CertificateInfo }>(URL);
      setInfo(res.status === 200 ? res.data : null);
    } catch {
      setInfo(null);
    }
  }, []);
  useEffect(() => {
    reload();
  }, [reload]);
  return { info, setInfo, reload };
}

/** Splits PEM text into its certificate and its private key, whatever the order. */
function splitPem(text: string): { certificate?: string; privateKey?: string } {
  const blocks = text.match(/-----BEGIN [A-Z ]+-----[\s\S]+?-----END [A-Z ]+-----/g) ?? [];
  return {
    certificate: blocks.find((b) => b.includes("BEGIN CERTIFICATE")),
    privateKey: blocks.find((b) => b.includes("PRIVATE KEY")),
  };
}

/** Drop or paste the certificate and its private key (PEM); checked by the agent before use. */
export const CertificateUploadDialog = ({
  open,
  onClose,
  onDone,
}: {
  open: boolean;
  onClose: () => void;
  onDone: (info: CertificateInfo) => void;
}) => {
  const [text, setText] = useState("");
  const [isSending, setIsSending] = useState(false);
  const { certificate, privateKey } = splitPem(text);

  const addFiles = async (files: FileList | null) => {
    if (!files) return;
    const contents = await Promise.all(Array.from(files).map((f) => f.text()));
    setText((prev) => [prev, ...contents].filter(Boolean).join("\n"));
  };

  const send = async () => {
    setIsSending(true);
    try {
      const res = await customInstance<{ status: number; data: CertificateInfo }>(URL, {
        method: "PUT",
        data: { certificate, privateKey },
      });
      toast.success("Certificate replaced; the wallet takes the new key");
      onDone(res.data);
      setText("");
      onClose();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "The certificate was not replaced");
    } finally {
      setIsSending(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(isOpen) => !isOpen && onClose()}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>Load your certificate</DialogTitle>
          <DialogDescription>
            The certificate and its private key, in PEM. Drop the files or paste them. The agent
            checks that they belong together and are valid; the wallet then gets a new DID with this
            key, so the credentials of the old one have to be asked for again.
          </DialogDescription>
        </DialogHeader>
        <div
          className="rounded-xl border border-dashed border-line-strong p-4 text-center text-xs text-muted-foreground"
          onDragOver={(e) => e.preventDefault()}
          onDrop={(e) => {
            e.preventDefault();
            addFiles(e.dataTransfer.files);
          }}
        >
          <Upload className="mx-auto mb-1 h-4 w-4" />
          Drop .pem / .crt / .key files here, or{" "}
          <label className="cursor-pointer text-primary underline">
            choose them
            <input
              type="file"
              multiple
              accept=".pem,.crt,.cer,.key"
              className="hidden"
              onChange={(e) => addFiles(e.target.files)}
            />
          </label>
        </div>
        <Textarea
          className="font-mono text-xs min-h-40"
          placeholder={"-----BEGIN CERTIFICATE-----\n...\n-----BEGIN PRIVATE KEY-----\n..."}
          value={text}
          onChange={(e) => setText(e.target.value)}
          spellCheck={false}
        />
        <div className="flex gap-2 text-xs">
          <Badge variant={certificate ? "default" : "outline"}>
            certificate {certificate ? "✓" : "missing"}
          </Badge>
          <Badge variant={privateKey ? "default" : "outline"}>
            private key {privateKey ? "✓" : "missing"}
          </Badge>
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={onClose} disabled={isSending}>
            Cancel
          </Button>
          <Button onClick={send} disabled={!certificate || !privateKey || isSending}>
            Replace
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
};

/** The certificate in use, and the way to replace it. */
export const IdentityCertificateCard = () => {
  const { info, setInfo } = useCertificate();
  const [open, setOpen] = useState(false);
  if (!info) return null;
  const until = info.notAfter ? new Date(info.notAfter).toLocaleDateString() : "?";
  return (
    <div className="p-4 rounded-2xl border border-line bg-surface-1 shadow-xs space-y-2">
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <FileKey className="h-4 w-4 text-primary" />
          <p className="text-sm font-semibold">Certificate</p>
          {info.isTest && <Badge variant="outline">test certificate</Badge>}
          {info.selfSigned && <Badge variant="outline">self-signed</Badge>}
        </div>
        <Button size="sm" variant="outline" onClick={() => setOpen(true)}>
          <Upload className="mr-1 h-3.5 w-3.5" />
          Replace
        </Button>
      </div>
      <p className="text-xs font-mono break-all">{info.subject}</p>
      <p className="text-xs text-muted-foreground">
        Issued by {info.issuer} · valid until {until}
        {info.organizationIdentifier ? ` · ${info.organizationIdentifier}` : ""}
      </p>
      <CertificateUploadDialog open={open} onClose={() => setOpen(false)} onDone={setInfo} />
    </div>
  );
};

/** On top of every page while the agent runs on a test certificate the root has not kept. */
export const TestCertificateBanner = () => {
  const { info, setInfo } = useCertificate();
  const [open, setOpen] = useState(false);
  if (!info || !info.isTest || info.testKept) return null;

  const keep = async () => {
    try {
      const res = await customInstance<{ status: number; data: CertificateInfo }>(
        `${URL}/keep-test`,
        {
          method: "POST",
        },
      );
      setInfo(res.data);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Not kept");
    }
  };

  return (
    <div className="w-full flex flex-wrap items-center gap-3 rounded-md border border-amber-500/30 bg-amber-500/10 px-3 py-1 text-sm">
      <AlertTriangle className="h-4 w-4 text-amber-600" />
      <span className="flex-1 min-w-48">
        <strong className="font-semibold">Test certificate in use</strong>
        <span className="ml-3 text-muted-foreground">
          Install your own certificate before production.
        </span>
      </span>
      <Button size="sm" variant="outline" onClick={keep}>
        Keep test certificate
      </Button>
      <Button size="sm" variant="outline" onClick={() => setOpen(true)}>
        Load certificate
      </Button>
      <CertificateUploadDialog open={open} onClose={() => setOpen(false)} onDone={setInfo} />
    </div>
  );
};
