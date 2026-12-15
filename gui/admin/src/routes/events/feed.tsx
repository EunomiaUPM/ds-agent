/*
 * Copyright (C) 2026 - Universidad Politécnica de Madrid - UPM
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program. If not, see <https://www.gnu.org/licenses/>.
 */

import { RecentActivity } from "shared/src/components/RecentActivity";
import { createFileRoute } from "@tanstack/react-router";
import { EventFeed } from "@eunomia/ui/events";
import { EventTopics } from "shared/src/lib/eventTopics";

export const Route = createFileRoute("/events/feed")({
  component: () => (
    <>
      <details className="mb-2 rounded-md border border-line px-3 py-2">
        <summary className="cursor-pointer font-medium">
          Recent activity by record · last 50 events
        </summary>
        <RecentActivity />
      </details>
      <EventFeed topics={EventTopics} />
    </>
  ),
});
