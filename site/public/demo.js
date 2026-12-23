// Démo : un petit bureau, un Dock, et les aperçus de Lucarne au survol.
const demo = document.querySelector(".demo");
const [panel, roof, dock, status] = [".panel", ".roof", ".dock", ".status"].map((s) => demo.querySelector(s));
const list = panel.querySelector("ul");
const text = demo.dataset;
const windows = [...demo.querySelectorAll(".desk .win")];
const icons = [...dock.querySelectorAll(".app")];
const closed = new Set();
let front = windows.length;
let shown = null;
let timer = 0;
let touched = false;

windows.forEach((w, i) => (w.style.zIndex = i));

const say = (message, title = "") => (status.textContent = message.replace("%", title));
const of = (app) => windows.filter((w) => w.dataset.app === app && !closed.has(w));
const later = (work, delay) => {
	clearTimeout(timer);
	timer = setTimeout(work, delay);
};

function button(name, label, act) {
	const element = document.createElement("button");
	element.type = "button";
	element.className = name;
	if (label) element.setAttribute("aria-label", label);
	element.addEventListener("click", act);
	return element;
}

function card(win) {
	const { title } = win.dataset;
	const item = document.createElement("li");
	item.className = "card";
	const small = win.classList.contains("gone");
	item.classList.toggle("small", small);

	const go = button("go", `${text.show} ${title}`, () => {
		choose(win);
		hide();
	});
	const thumb = document.createElement("span");
	thumb.className = "thumb";
	const copy = win.cloneNode(true);
	copy.classList.remove("gone", "chosen");
	copy.removeAttribute("style");
	copy.inert = true;
	thumb.append(copy);
	if (small) {
		const badge = document.createElement("span");
		badge.className = "badge";
		badge.textContent = text.badge;
		thumb.append(badge);
	}
	const name = document.createElement("span");
	name.className = "name";
	name.textContent = title;
	go.append(thumb, name);

	const shut = button("tool shut", `${text.close} ${title}`, () => {
		closed.add(win);
		win.classList.add("gone");
		const empty = of(shown).length === 0;
		say(empty ? text.empty : text.closed, title);
		refresh();
	});
	const mini = button("tool mini", `${text.minimize} ${title}`, () => {
		const reduced = win.classList.toggle("gone");
		if (!reduced) win.style.zIndex = ++front;
		say(reduced ? text.minimized : text.restored, title);
		refresh();
	});
	item.append(go, shut, mini);
	return item;
}

function choose(win) {
	win.classList.remove("gone", "chosen");
	win.style.zIndex = ++front;
	void win.offsetWidth; // relance l'animation
	win.classList.add("chosen");
	say(text.focus, win.dataset.title);
}

function show(app) {
	shown = app;
	refresh();
}

function refresh() {
	for (const icon of icons) {
		icon.classList.toggle("closed", of(icon.dataset.app).length === 0);
		icon.setAttribute("aria-expanded", icon.dataset.app === shown);
	}
	const open = shown ? of(shown) : [];
	if (!open.length) return hide();
	const focused = [...list.querySelectorAll("button")].indexOf(document.activeElement);
	list.replaceChildren(...open.map(card));
	panel.hidden = false;
	const icon = icons.find((i) => i.dataset.app === shown);
	const middle = icon.getBoundingClientRect().left + icon.offsetWidth / 2 - roof.getBoundingClientRect().left;
	const most = roof.clientWidth - panel.offsetWidth - 8;
	panel.style.left = `${Math.max(8, Math.min(most, middle - panel.offsetWidth / 2))}px`;
	if (focused >= 0) list.querySelectorAll("button")[Math.min(focused, list.querySelectorAll("button").length - 1)].focus();
}

function hide() {
	const inside = panel.contains(document.activeElement);
	const icon = icons.find((i) => i.dataset.app === shown);
	shown = null;
	panel.hidden = true;
	icons.forEach((i) => i.setAttribute("aria-expanded", "false"));
	if (inside) icon?.focus({ preventScroll: true });
}

for (const icon of icons) {
	const { app } = icon.dataset;
	icon.addEventListener("pointerenter", (event) => {
		if (event.pointerType !== "mouse") return;
		touched = true;
		if (shown !== app) later(() => show(app), shown ? 90 : 160);
	});
	icon.addEventListener("click", (event) => {
		touched = true;
		clearTimeout(timer);
		if (!of(app).length) {
			windows.filter((w) => w.dataset.app === app).forEach((w) => {
				closed.delete(w);
				w.classList.remove("gone");
			});
			return show(app);
		}
		// À la souris, comme dans le vrai Dock : les fenêtres de l'app passent devant.
		if (event.pointerType === "mouse") {
			of(app).forEach((w) => (w.style.zIndex = ++front));
			return hide();
		}
		if (shown === app) return hide();
		show(app);
		if (event.detail === 0) list.querySelector("button")?.focus({ preventScroll: true });
	});
}

for (const zone of [panel, dock]) {
	zone.addEventListener("pointerenter", () => zone === panel && clearTimeout(timer));
	zone.addEventListener("pointerleave", (event) => {
		if (event.pointerType === "mouse" && touched) later(hide, 300);
	});
}
panel.addEventListener("pointerenter", () => (touched = true));
demo.addEventListener("keydown", (event) => event.key === "Escape" && hide());
addEventListener("resize", () => shown && refresh());

// L'aperçu est déjà ouvert à l'arrivée, pour montrer de quoi il s'agit.
show("notes");

const copy = document.querySelector(".copy");
copy.addEventListener("click", async () => {
	const label = copy.textContent;
	const pre = document.getElementById("command");
	try {
		await navigator.clipboard.writeText(pre.textContent);
		copy.textContent = copy.dataset.done;
		setTimeout(() => (copy.textContent = label), 1800);
	} catch {
		getSelection().selectAllChildren(pre);
	}
});
