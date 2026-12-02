"use client";

import { MapPin } from "lucide-react";
import { useState } from "react";
import { SelectField, TextAreaField } from "@/components/ui/field";
import { Switch } from "@/components/ui/switch";
import { RealnessCard } from "@/features/creator/realness-card";
import { StatsTrend } from "@/features/creator/stats-trend";
import { MediaGrid } from "@/features/media-kit/media-grid";
import type { IgMedia, RealnessBreakdown, Snapshot } from "@/lib/api/types";

// Fictional demo data, shaped like the API's (no real accounts).
const BREAKDOWN: RealnessBreakdown = {
  score: 82,
  band: "high",
  insufficient_data: false,
  engagement_rate: 5.4,
  posts_used: 24,
  factors: [
    { key: "engagement", points: 40, max: 40, reason: { key: "engagement_in_band", text: "", tone: "positive", value: 5.4 } },
    { key: "like_consistency", points: 20, max: 20, reason: { key: "likes_natural", text: "", tone: "positive", value: null } },
    { key: "comment_quality", points: 12, max: 20, reason: { key: "comments_low", text: "", tone: "negative", value: 0.6 } },
    { key: "growth_sanity", points: 15, max: 20, reason: { key: "growth_unknown", text: "", tone: "neutral", value: null } },
    { key: "follow_ratio", points: -5, max: 0, reason: { key: "follow_ratio_high", text: "", tone: "negative", value: 1.8 } },
  ],
  reasons: [
    { key: "comments_low", text: "", tone: "negative", value: 0.6 },
    { key: "follow_ratio_high", text: "", tone: "negative", value: 1.8 },
    { key: "growth_unknown", text: "", tone: "neutral", value: null },
    { key: "engagement_in_band", text: "", tone: "positive", value: 5.4 },
  ],
};

const SNAPSHOTS: Snapshot[] = Array.from({ length: 30 }, (_, i) => {
  const day = new Date(Date.UTC(2026, 10, 2 + i));
  return {
    taken_on: day.toISOString().slice(0, 10),
    followers_count: 12_400 + i * 38 + ((i * 7) % 5) * 21,
    engagement_rate: Math.round((5.0 + ((i * 37) % 11) / 10 - (i % 4) * 0.15) * 100) / 100,
    realness: 82,
  };
});

const MEDIA: IgMedia[] = (
  [
    ["VIDEO", null, 1840, 64],
    ["IMAGE", "/missing-demo-thumbnail.jpg", 920, 31],
    ["CAROUSEL_ALBUM", null, 1312, 48],
    ["VIDEO", null, 2210, 97],
  ] as const
).map(([media_type, thumbnail_url, like_count, comments_count], i) => ({
  id: `demo-${i}`,
  permalink: `https://www.instagram.com/p/demo${i}/`,
  caption: null,
  media_type,
  thumbnail_url,
  like_count,
  comments_count,
  posted_at: "2026-11-30T10:00:00Z",
}));

/** Creator data components with demo data: Real-ness, the stats trend, media tiles, form controls. */
export function DataDemo() {
  const [paidOnly, setPaidOnly] = useState(true);
  const [city, setCity] = useState("");
  return (
    <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_22rem] lg:items-start">
      <div className="space-y-6">
        <div className="box rounded-3xl p-5 md:p-6">
          <StatsTrend snapshots={SNAPSHOTS} headingLevel="h3" />
        </div>
        <div className="box @container rounded-3xl p-5 md:p-6">
          <MediaGrid media={MEDIA} />
        </div>
        <div className="box space-y-5 rounded-3xl p-5 md:p-6">
          <Switch
            label="Paid deals only"
            description={paidOnly ? "Brands can only send paid offers." : "Open to barter too."}
            checked={paidOnly}
            onChange={setPaidOnly}
          />
          <SelectField
            label="City"
            icon={<MapPin />}
            value={city}
            onChange={(e) => setCity(e.target.value)}
            placeholder="Choose your city"
            options={[
              { value: "karachi", label: "Karachi" },
              { value: "lahore", label: "Lahore" },
            ]}
          />
          <TextAreaField label="Bio" hint="Multi-line, with a counter." counter="0 / 1000" rows={3} />
        </div>
      </div>
      <RealnessCard score={82} breakdown={BREAKDOWN} />
    </div>
  );
}
