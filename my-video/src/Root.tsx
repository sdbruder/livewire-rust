import { Composition } from "remotion";
import { LivewireRustLaunch } from "./Composition";

export const RemotionRoot: React.FC = () => {
  return (
    <Composition
      id="LivewireRustLaunch"
      component={LivewireRustLaunch}
      durationInFrames={1020}
      fps={30}
      width={1080}
      height={1080}
    />
  );
};
