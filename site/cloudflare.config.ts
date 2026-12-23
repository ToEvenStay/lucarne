import { defineConfig } from "cf/config";

// Page de Lucarne : des fichiers statiques, aucun code serveur.
export default defineConfig({
	worker: {
		name: "lucarne",
		compatibilityDate: "2026-12-16",
		assets: { notFoundHandling: "404-page" },
		domains: ["lucarne.toevenstay.com"],
	},
});
