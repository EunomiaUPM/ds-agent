import {
  Archive,
  LayoutDashboard,
  FileJson,
  Library,
  Link2,
  Plug,
  ArrowLeftRight,
  Feather,
  Handshake,
  Users,
  Search,
  Wallet,
  ShieldCheck,
  KeyRound,
  Radio,
  Puzzle,
} from "lucide-react";
import { type NavGroup } from "@eunomia/ui";

export const NAV_GROUPS: NavGroup[] = [
  {
    title: "Dataspace",
    items: [
      { title: "Overview", url: "/", icon: LayoutDashboard },
      { title: "Dataspace Catalog", url: "/catalog", icon: Search },
      { title: "Granted Participants", url: "/participants", icon: Users },
      { title: "Connections", url: "/connections", icon: Link2 },
      { title: "Credential Requests", url: "/authority", icon: ShieldCheck },
    ],
  },
  {
    title: "Contracts",
    items: [
      { title: "Negotiations", url: "/contract-negotiation", icon: Feather },
      { title: "Agreements", url: "/agreements", icon: Handshake },
      { title: "Transfers", url: "/transfer-process", icon: ArrowLeftRight },
    ],
  },
  {
    title: "Publishing",
    items: [
      { title: "My Catalog", url: "/my-catalog", icon: Archive },
      { title: "Data Schemas", url: "/my-catalog/schemas", icon: FileJson },
      { title: "Policy Library", url: "/my-catalog/policies", icon: Library },
      {
        title: "Connector Templates",
        url: "/my-catalog/connectors",
        section: "/my-catalog/connectors",
        icon: Plug,
      },
    ],
  },
  {
    title: "Agent",
    items: [
      { title: "Wallet", url: "/wallet/info", section: "/wallet", icon: Wallet },
      {
        title: "Keystore",
        url: "/keystore/parameters",
        section: "/keystore",
        icon: KeyRound,
      },
      { title: "Events", url: "/events/feed", section: "/events", icon: Radio },
      { title: "Extensions", url: "/extensions", icon: Puzzle },
    ],
  },
];
