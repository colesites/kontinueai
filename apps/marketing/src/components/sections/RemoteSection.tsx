import { Reveal } from "@/components/anim/Reveal";
import {
	PhoneFrame,
	SectionHeading,
} from "@/components/marketing/ProductFrame";
import { TrackedLink } from "@/components/marketing/TrackedLink";
import { product } from "@/data/product";

const actions = [
	["Approve", "Allow or deny a command before it runs."],
	["Answer", "Reply when an agent has a question."],
	["Start", "Send a new prompt to any project on your computer."],
	["Stop", "End a run that’s heading the wrong way."],
];

/** Steering the desktop app from a phone. */
export function RemoteSection() {
	return (
		<section id="mobile" className="overflow-hidden py-20 lg:py-28">
			<div className="mx-auto grid max-w-6xl items-center gap-14 px-5 lg:grid-cols-2 lg:gap-16 lg:px-8">
				<Reveal className="order-last flex items-start justify-center gap-5 lg:order-first">
					<PhoneFrame
						src="/product/phone-threads.webp"
						alt="Threads running on Ada’s MacBook, listed on a phone by project"
						className="w-[46%] max-w-60 max-sm:rounded-[1.6rem] max-sm:p-1 max-sm:[&>div]:rounded-[1.35rem]"
					/>
					<PhoneFrame
						src="/product/phone-approval.webp"
						alt="An agent on the computer asking the phone for permission to run a database migration"
						className="mt-14 w-[46%] max-w-60 max-sm:rounded-[1.6rem] max-sm:p-1 max-sm:[&>div]:rounded-[1.35rem]"
					/>
				</Reveal>

				<div>
					<Reveal>
						<SectionHeading title="Leave your desk. Keep the work moving.">
							Your agents keep running on your computer while you follow along
							from your phone.
						</SectionHeading>
					</Reveal>
					<Reveal as="dl" stagger={0.06} className="mt-8">
						{actions.map(([name, text]) => (
							<div
								key={name}
								data-anim
								className="grid grid-cols-[6rem_1fr] gap-4 border-t border-border py-4"
							>
								<dt className="font-medium">{name}</dt>
								<dd className="text-muted-foreground">{text}</dd>
							</div>
						))}
					</Reveal>
					<Reveal className="mt-6">
						<TrackedLink
							href={`${product.company.appUrl}/kode`}
							target="_blank"
							rel="noopener noreferrer"
							eventName="remote_control_clicked"
							eventProperties={{ location: "homepage" }}
							variant="outline"
						>
							Open in your phone’s browser
						</TrackedLink>
						<p className="mt-4 text-sm text-muted-foreground">
							The iPhone and Android apps are coming soon.
						</p>
					</Reveal>
				</div>
			</div>
		</section>
	);
}
