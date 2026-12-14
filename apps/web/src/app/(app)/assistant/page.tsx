import type { Metadata } from "next";
import { AssistantClient } from "../../../features/assistant/components/AssistantClient";

export const metadata: Metadata = {
	title: "Kontinue AI - Assistant",
};

export default function AssistantPage() {
	return <AssistantClient />;
}
