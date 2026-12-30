import * as Cloudflare from "@alchemy.run/cloudflare";
import * as Alchemy from "alchemy";
import * as Effect from "effect/Effect";

export default Alchemy.Stack(
  "ballpoint-site",
  {
    providers: Cloudflare.providers(),
    state: Cloudflare.state(),
  },
  Effect.gen(function* () {
    const stage = yield* Alchemy.Stage;
    const website = yield* Cloudflare.Website.StaticSite("Website", {
      name: stage === "prod" ? "ballpoint" : `ballpoint-${stage}`,
      workersDev: stage !== "prod",
      routes:
        stage === "prod"
          ? [
              { pattern: "osbyrne.me/ballpoint", zoneId: "0cb5a43c6c2deaef9350d35778c30df4" },
              { pattern: "osbyrne.me/ballpoint/*", zoneId: "0cb5a43c6c2deaef9350d35778c30df4" },
            ]
          : [],
      command: "bun run build",
      outdir: "dist",
      memo: {
        include: [
          "src/**",
          "public/**",
          "index.html",
          "vite.config.ts",
          "package.json",
          "bun.lock",
        ],
      },
    });

    return {
      url: stage === "prod" ? "https://osbyrne.me/ballpoint/" : website.url,
    };
  }),
);
