import type { Metadata } from 'next';
import { Inter } from 'next/font/google';
import { Provider } from '@/components/provider';
import './global.css';
import { BackgroundGrid } from '@/components/background-grid';

const inter = Inter({
  subsets: ['latin'],
});

export const metadata: Metadata = {
  metadataBase: new URL('https://eunomiaupm.github.io/ds-agent'),
  title: {
    default: 'Eunomia DS-Agent — Sovereign Dataspace Protocol Connector',
    template: '%s | Eunomia DS-Agent',
  },
  description:
    'Rust-native Dataspace Protocol 2025-1 connector with Self-Sovereign Identity, DCAT-AP 3.0.1 catalogs, ODRL contract negotiation, and governed HTTP & Kafka data plane.',
};

export default function Layout({ children }: LayoutProps<'/'>) {
  return (
    <html lang="en" className={inter.className} suppressHydrationWarning>
      <body className="flex min-h-screen flex-col">
        <Provider>
          <BackgroundGrid />
          {children}
        </Provider>
      </body>
    </html>
  );
}
