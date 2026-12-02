import { useEffect } from "react";

import { PasswordDialog } from "@/components/PasswordDialog";
import { Sidebar } from "@/components/Sidebar";
import { bridge } from "@/lib/bridge";
import { Home } from "@/screens/Home";
import { ToolScreen } from "@/screens/ToolScreen";
import { ViewerScreen } from "@/screens/ViewerScreen";
import { useJobs } from "@/stores/jobs";
import { applyTheme, useUi } from "@/stores/ui";

export function App() {
  const screen = useUi((s) => s.screen);
  const theme = useUi((s) => s.theme);
  const apply = useJobs((s) => s.apply);

  useEffect(() => {
    applyTheme(theme);
  }, [theme]);

  useEffect(() => {
    const unlisten = bridge.onJobEvent(apply);
    return () => {
      void unlisten.then((f) => {
        f();
      });
    };
  }, [apply]);

  return (
    <div className="flex h-full overflow-hidden">
      <Sidebar />
      {screen.name === "home" && <Home />}
      {screen.name === "tool" && <ToolScreen key={screen.toolId} toolId={screen.toolId} />}
      {screen.name === "viewer" && <ViewerScreen key={screen.path} path={screen.path} />}
      <PasswordDialog />
    </div>
  );
}
