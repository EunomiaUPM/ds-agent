import { useCallback } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { customInstance } from "shared/src/data/orval-mutator";

export const CERTIFICATE_URL = "/v1/keystore/identity/certificate";
const CERTIFICATE_QUERY_KEY = ["keystore-identity-certificate"];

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

/** The certificate in use; `null` when it cannot be read (no root, or no keystore). */
export function useCertificate() {
  const queryClient = useQueryClient();
  const { data: info = null, refetch } = useQuery({
    queryKey: CERTIFICATE_QUERY_KEY,
    queryFn: async () => {
      try {
        const res = await customInstance<{ status: number; data: CertificateInfo }>(
          CERTIFICATE_URL,
        );
        return res.status === 200 ? res.data : null;
      } catch {
        return null;
      }
    },
    retry: false,
  });
  const setInfo = useCallback(
    (next: CertificateInfo | null) => queryClient.setQueryData(CERTIFICATE_QUERY_KEY, next),
    [queryClient],
  );
  const reload = useCallback(async () => {
    await refetch();
  }, [refetch]);
  return { info, setInfo, reload };
}
