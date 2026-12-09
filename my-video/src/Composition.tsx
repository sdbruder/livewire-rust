import type { CSSProperties, ReactNode } from "react";
import {
  Easing,
  interpolate,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";
import {
  linearTiming,
  TransitionSeries,
} from "@remotion/transitions";
import { slide } from "@remotion/transitions/slide";

const BG = "#0a0c10";
const FG = "#e9edf3";
const MUTED = "#9aa4b2";
const ACCENT = "#7c3aed";
const MONO = "Menlo, monospace";
const SANS = "Arial, Helvetica, sans-serif";

const clamp = {
  extrapolateLeft: "clamp" as const,
  extrapolateRight: "clamp" as const,
};

const Reveal = ({
  delay = 0,
  children,
  style,
}: {
  delay?: number;
  children: ReactNode;
  style?: CSSProperties;
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  return (
    <div
      style={{
        opacity: interpolate(frame, [delay, delay + 0.55 * fps], [0, 1], {
          ...clamp,
          easing: Easing.spring({ damping: 200 }),
        }),
        translate: interpolate(
          frame,
          [delay, delay + 0.65 * fps],
          ["0px 42px", "0px 0px"],
          { ...clamp, easing: Easing.spring({ damping: 200 }) },
        ),
        ...style,
      }}
    >
      {children}
    </div>
  );
};

const Ambient = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const x = interpolate(frame, [0, 10 * fps], [72, 28], clamp);
  const y = interpolate(frame, [0, 10 * fps], [20, 76], clamp);

  return (
    <div
      style={{
        position: "absolute",
        inset: 0,
        backgroundImage: [
          `radial-gradient(circle at ${x}% ${y}%, rgba(124,58,237,0.32), transparent 42%)`,
          "linear-gradient(rgba(154,164,178,0.045) 1px, transparent 1px)",
          "linear-gradient(90deg, rgba(154,164,178,0.045) 1px, transparent 1px)",
        ].join(","),
        backgroundSize: "auto, 72px 72px, 72px 72px",
      }}
    />
  );
};

const ChapterLabel = ({ children }: { children: ReactNode }) => (
  <div
    style={{
      color: ACCENT,
      fontFamily: MONO,
      fontSize: 24,
      letterSpacing: 2,
      textTransform: "uppercase",
    }}
  >
    {children}
  </div>
);

const Headline = ({ children }: { children: ReactNode }) => (
  <h1
    style={{
      margin: 0,
      color: FG,
      fontFamily: SANS,
      fontSize: 88,
      fontWeight: 700,
      letterSpacing: -2.5,
      lineHeight: 1.06,
    }}
  >
    {children}
  </h1>
);

const Supporting = ({ children }: { children: ReactNode }) => (
  <p
    style={{
      margin: "34px 0 0",
      color: MUTED,
      fontFamily: SANS,
      fontSize: 30,
      lineHeight: 1.45,
      maxWidth: 820,
    }}
  >
    {children}
  </p>
);

const Scene = ({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}) => {
  const { height, width } = useVideoConfig();
  return (
    <div
      style={{
        position: "absolute",
        inset: 0,
        overflow: "hidden",
        background: BG,
        width,
        height,
      }}
    >
      <Ambient />
      <div style={{ position: "absolute", left: 80, top: 76 }}>
        <Reveal>
          <ChapterLabel>{label}</ChapterLabel>
        </Reveal>
      </div>
      <div style={{ position: "absolute", left: 80, top: 200, right: 80 }}>
        {children}
      </div>
      <div
        style={{
          position: "absolute",
          bottom: 70,
          left: 80,
          height: 4,
          width: 54,
          background: ACCENT,
          boxShadow: `0 0 24px ${ACCENT}`,
        }}
      />
    </div>
  );
};

const TitleScene = () => (
  <Scene label="Livewire for Rust">
    <Reveal delay={4}>
      <div style={{ color: FG, fontFamily: SANS, fontWeight: 700 }}>
        <span style={{ fontSize: 132, letterSpacing: -6 }}>livewire</span>
        <span style={{ color: ACCENT, fontSize: 132 }}>·</span>
        <span style={{ fontSize: 132, letterSpacing: -6 }}>rust</span>
      </div>
    </Reveal>
    <Reveal delay={18}>
      <div
        style={{
          marginTop: 20,
          color: MUTED,
          fontFamily: MONO,
          fontSize: 34,
        }}
      >
        0.1.14
      </div>
    </Reveal>
    <Reveal delay={30} style={{ marginTop: 100 }}>
      <Headline>
        Reactive components.
        <br />
        Written in Rust.
      </Headline>
    </Reveal>
    <Reveal delay={44}>
      <Supporting>Documentation for agents, shipped with the crate.</Supporting>
    </Reveal>
  </Scene>
);

const Node = ({
  title,
  detail,
  x,
  y,
}: {
  title: string;
  detail: string;
  x: number;
  y: number;
}) => (
  <div
    style={{
      position: "absolute",
      left: x,
      top: y,
      width: 230,
      padding: "22px 24px",
      border: `2px solid ${ACCENT}`,
      borderRadius: 18,
      background: "#10141a",
      boxShadow: "0 18px 60px rgba(0,0,0,0.35)",
    }}
  >
    <div style={{ color: FG, fontSize: 29, fontWeight: 600 }}>{title}</div>
    <div style={{ color: MUTED, fontFamily: MONO, fontSize: 20, marginTop: 10 }}>
      {detail}
    </div>
  </div>
);

const ProtocolScene = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const packetX = interpolate(frame, [1 * fps, 4.2 * fps], [20, 680], clamp);
  const packetY = interpolate(frame, [1 * fps, 4.2 * fps], [0, 90], clamp);
  return (
    <Scene label="01 / The protocol">
      <Reveal delay={2}>
        <Headline>
          The Livewire 4 protocol,
          <br />
          implemented in Rust.
        </Headline>
      </Reveal>
      <div style={{ position: "relative", height: 410, marginTop: 60 }}>
        <Reveal delay={12}>
          <Node title="Snapshot" detail="state + HMAC" x={0} y={100} />
        </Reveal>
        <Reveal delay={20}>
          <Node title="Update" detail="one endpoint" x={350} y={100} />
        </Reveal>
        <Reveal delay={28}>
          <Node title="HTML + effects" detail="the response" x={700} y={100} />
        </Reveal>
        <div
          style={{
            position: "absolute",
            left: packetX,
            top: packetY + 190,
            width: 18,
            height: 18,
            borderRadius: 9,
            background: ACCENT,
            boxShadow: `0 0 26px 8px ${ACCENT}`,
          }}
        />
      </div>
      <Reveal delay={40}>
        <Supporting>
          The browser runtime stays upstream. The server speaks Rust.
        </Supporting>
      </Reveal>
    </Scene>
  );
};

const CODE = [
  "#[derive(Default, LivewireComponent)]",
  "#[livewire(view = \"livewire.counter\")]",
  "pub struct Counter {",
  "    pub count: i64,",
  "}",
  "",
  "#[component]",
  "impl Counter {",
  "    pub fn increment(&mut self) {",
  "        self.count += 1;",
  "    }",
  "}",
];

const CodeWindow = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const count = Math.min(3, Math.floor(frame / (1.3 * fps)));
  return (
    <div
      style={{
        marginTop: 42,
        padding: "26px 32px",
        borderRadius: 18,
        border: "1px solid #303846",
        background: "#0d1117",
        boxShadow: "0 24px 80px rgba(0,0,0,0.4)",
      }}
    >
      <div style={{ display: "flex", gap: 8, marginBottom: 24 }}>
        {["#e35d6a", "#e6b34a", "#61c454"].map((color) => (
          <div
            key={color}
            style={{ width: 14, height: 14, borderRadius: 7, background: color }}
          />
        ))}
        <span
          style={{
            marginLeft: 16,
            color: MUTED,
            fontFamily: MONO,
            fontSize: 19,
          }}
        >
          counter.rs
        </span>
      </div>
      <div style={{ fontFamily: MONO, fontSize: 22, lineHeight: 1.55 }}>
        {CODE.map((line, index) => {
          const start = 8 + index * 2.2;
          const chars = Math.floor(
            interpolate(frame, [start, start + 1.1 * fps], [0, line.length], clamp),
          );
          return (
            <div key={index} style={{ color: index < 2 ? "#c792ea" : FG }}>
              {line.slice(0, chars)}
              {index === CODE.length - 1 && frame % (0.65 * fps) < 0.32 * fps ? (
                <span style={{ color: ACCENT }}>▌</span>
              ) : null}
            </div>
          );
        })}
      </div>
      <div
        style={{
          position: "absolute",
          right: 112,
          top: 710,
          color: ACCENT,
          fontFamily: MONO,
          fontSize: 64,
          fontWeight: 700,
        }}
      >
        {count}
      </div>
    </div>
  );
};

const ComponentsScene = () => (
  <Scene label="02 / Components">
    <Reveal delay={2}>
      <Headline>
        Typed components.
        <br />
        Jinja views.
      </Headline>
    </Reveal>
    <Reveal delay={16} style={{ position: "relative" }}>
      <CodeWindow />
    </Reveal>
  </Scene>
);

const Lane = ({
  label,
  start,
  duration,
}: {
  label: string;
  start: number;
  duration: number;
}) => {
  const frame = useCurrentFrame();
  const progress = interpolate(frame, [start, start + duration], [0, 100], clamp);
  return (
    <div style={{ marginTop: 28 }}>
      <div style={{ color: FG, fontFamily: MONO, fontSize: 24 }}>{label}</div>
      <div
        style={{
          marginTop: 12,
          height: 14,
          borderRadius: 7,
          background: "#202734",
          overflow: "hidden",
        }}
      >
        <div
          style={{
            width: `${progress}%`,
            height: "100%",
            borderRadius: 7,
            background: `linear-gradient(90deg, ${ACCENT}, #b490ff)`,
            boxShadow: `0 0 18px ${ACCENT}`,
          }}
        />
      </div>
    </div>
  );
};

const AsyncScene = () => (
  <Scene label="03 / Async">
    <Reveal delay={2}>
      <Headline>
        Async actions are awaited
        <br />
        before the render.
      </Headline>
    </Reveal>
    <div style={{ marginTop: 54 }}>
      <Reveal delay={12}>
        <Lane label="query" start={12} duration={1.2 * 30} />
      </Reveal>
      <Reveal delay={20}>
        <Lane label="job" start={20} duration={1.6 * 30} />
      </Reveal>
      <Reveal delay={28}>
        <Lane label="stream" start={28} duration={2.1 * 30} />
      </Reveal>
    </div>
    <Reveal delay={44}>
      <Supporting>
        A query, a job, a stream: the template never reads half-finished state.
      </Supporting>
    </Reveal>
  </Scene>
);

const DocPage = ({
  title,
  detail,
  index,
}: {
  title: string;
  detail: string;
  index: number;
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const delay = 12 + index * 4;
  const startX = (index - 1) * 180;
  const startY = index === 1 ? 60 : index === 0 ? -40 : 140;
  return (
    <div
      style={{
        position: "absolute",
        left: 110 + index * 280,
        top: 140 + index * 40,
        width: 330,
        height: 400,
        padding: 28,
        borderRadius: 16,
        border: "1px solid #303846",
        background: "#10141a",
        boxShadow: "0 22px 70px rgba(0,0,0,0.4)",
        opacity: interpolate(frame, [delay, delay + 0.6 * fps], [0, 1], {
          ...clamp,
          easing: Easing.spring({ damping: 200 }),
        }),
        translate: interpolate(
          frame,
          [delay, delay + 0.75 * fps],
          [`${startX}px ${startY}px`, "0px 0px"],
          { ...clamp, easing: Easing.spring({ damping: 200 }) },
        ),
        rotate: interpolate(
          frame,
          [delay, delay + 0.75 * fps],
          [`${(index - 1) * 9}deg`, `${(index - 1) * 3}deg`],
          { ...clamp, easing: Easing.spring({ damping: 200 }) },
        ),
      }}
    >
      <div style={{ color: ACCENT, fontFamily: MONO, fontSize: 22 }}>
        docs/{title}
      </div>
      <div style={{ color: FG, fontSize: 30, fontWeight: 600, marginTop: 28 }}>
        {detail}
      </div>
      <div
        style={{
          marginTop: 26,
          height: 8,
          width: 180,
          background: "#2a3444",
          boxShadow: "0 20px 0 #2a3444, 0 40px 0 #2a3444, 0 60px 0 #2a3444",
        }}
      />
    </div>
  );
};

const AgentsScene = () => (
  <Scene label="04 / Docs for agents">
    <Reveal delay={2}>
      <Headline>
        The guide ships
        <br />
        in the crate.
      </Headline>
    </Reveal>
    <div style={{ position: "relative", height: 590, marginTop: 40 }}>
      <DocPage title="components.md" detail="Component shape" index={0} />
      <DocPage title="SKILL.md" detail="Agent instructions" index={1} />
      <DocPage title="testing.md" detail="Protocol tests" index={2} />
    </div>
    <Reveal delay={38}>
      <Supporting>
        Version-matched Markdown, plus <span style={{ color: FG }}>livewire:ai</span>,
        which writes the skill and AGENTS.md.
      </Supporting>
    </Reveal>
  </Scene>
);

const LiveScene = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const radius = interpolate(frame, [0, 5 * fps], [0, 1], clamp);
  return (
    <Scene label="05 / Live">
      <Reveal delay={2}>
        <Headline>
          Real examples,
          <br />
          running live.
        </Headline>
      </Reveal>
      <div style={{ display: "flex", gap: 20, marginTop: 70 }}>
        {["counter", "task board", "streamer"].map((label, index) => (
          <Reveal key={label} delay={12 + index * 6}>
            <div
              style={{
                padding: "20px 28px",
                border: `2px solid ${ACCENT}`,
                borderRadius: 14,
                color: FG,
                fontFamily: MONO,
                fontSize: 24,
                background: "#10141a",
              }}
            >
              {label}
            </div>
          </Reveal>
        ))}
      </div>
      <Reveal delay={32} style={{ marginTop: 100 }}>
        <div style={{ color: FG, fontFamily: MONO, fontSize: 38 }}>
          live.livewirerust.com
        </div>
      </Reveal>
      <Reveal delay={40}>
        <div style={{ color: MUTED, fontFamily: MONO, fontSize: 30, marginTop: 26 }}>
          livewirerust.com
        </div>
      </Reveal>
      <div
        style={{
          position: "absolute",
          right: 100,
          bottom: 80,
          width: 14 * radius,
          height: 14 * radius,
          borderRadius: 7 * radius,
          background: ACCENT,
          boxShadow: `0 0 ${80 * radius}px ${30 * radius}px ${ACCENT}`,
        }}
      />
    </Scene>
  );
};

export const LivewireRustLaunch = () => {
  const { fps } = useVideoConfig();
  return (
    <TransitionSeries>
      <TransitionSeries.Sequence name="Title" durationInFrames={6 * fps}>
        <TitleScene />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition
        presentation={slide({ direction: "from-right" })}
        timing={linearTiming({ durationInFrames: 12 })}
        motionBlur={{ shutterAngle: 180, samples: 8 }}
      />
      <TransitionSeries.Sequence name="Protocol" durationInFrames={6 * fps}>
        <ProtocolScene />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition
        presentation={slide({ direction: "from-right" })}
        timing={linearTiming({ durationInFrames: 12 })}
        motionBlur={{ shutterAngle: 180, samples: 8 }}
      />
      <TransitionSeries.Sequence name="Components" durationInFrames={6 * fps}>
        <ComponentsScene />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition
        presentation={slide({ direction: "from-right" })}
        timing={linearTiming({ durationInFrames: 12 })}
        motionBlur={{ shutterAngle: 180, samples: 8 }}
      />
      <TransitionSeries.Sequence name="Async" durationInFrames={6 * fps}>
        <AsyncScene />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition
        presentation={slide({ direction: "from-right" })}
        timing={linearTiming({ durationInFrames: 12 })}
        motionBlur={{ shutterAngle: 180, samples: 8 }}
      />
      <TransitionSeries.Sequence name="Agents" durationInFrames={6 * fps}>
        <AgentsScene />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition
        presentation={slide({ direction: "from-right" })}
        timing={linearTiming({ durationInFrames: 12 })}
        motionBlur={{ shutterAngle: 180, samples: 8 }}
      />
      <TransitionSeries.Sequence name="Live" durationInFrames={6 * fps}>
        <LiveScene />
      </TransitionSeries.Sequence>
    </TransitionSeries>
  );
};

export const MyComposition = LivewireRustLaunch;
