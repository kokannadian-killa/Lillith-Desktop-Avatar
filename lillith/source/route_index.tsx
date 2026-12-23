import { createFileRoute } from "@tanstack/react-router";
import { LillithStage } from "@/components/lillith-stage";

export const Route = createFileRoute("/")({ component: Home });

function Home() {
  return <LillithStage />;
}
