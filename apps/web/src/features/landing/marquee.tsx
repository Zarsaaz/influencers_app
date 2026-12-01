import { Asterisk } from "lucide-react";
import { cn } from "@/lib/cn";

const NICHES = ["Skincare", "Streetwear", "Cafés", "Tech", "Modest fashion", "Food", "Fitness", "Gaming", "Beauty", "Travel"];
const CITIES = ["Lahore", "Karachi", "Islamabad", "Peshawar", "Faisalabad", "Multan", "Quetta", "Hyderabad", "Sialkot", "Rawalpindi"];

/** Two tilted ticker bands. Pure CSS animation (paused on hover, off for reduced motion). */
export function Marquee() {
  return (
    <section aria-label="Niches and cities" className="relative overflow-hidden py-10 md:py-14">
      <Band items={NICHES} className="relative z-10 -rotate-2 bg-volt" />
      <Band items={CITIES} reverse className="mt-6 rotate-2 bg-pink md:mt-8" />
    </section>
  );
}

function Band({ items, reverse, className }: { items: string[]; reverse?: boolean; className?: string }) {
  const row = [...items, ...items];
  return (
    <div className={cn("-mx-[5%] w-[110%] border-y-2 border-ink py-3 text-ink md:py-4", className)}>
      <div
        className={cn(
          "flex w-max hover:[animation-play-state:paused]",
          reverse ? "animate-marquee-reverse" : "animate-marquee",
        )}
      >
        {row.map((item, i) => (
          <span key={`${item}-${i}`} className="flex items-center" aria-hidden={i >= items.length}>
            <span className="px-5 font-display text-2xl font-extrabold uppercase tracking-tight md:px-7 md:text-4xl">
              {item}
            </span>
            <Asterisk className="size-6 md:size-8" strokeWidth={3} aria-hidden />
          </span>
        ))}
      </div>
    </div>
  );
}
