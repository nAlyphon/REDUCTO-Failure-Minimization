const labels = {"ddmin": "Classical ddmin", "dependency-aware": "Dependency-aware"};
const reasons = {
  reproduced: "The configured synthetic failure signature was reproduced.",
  invalid: "At least one retained event requires an event that was removed.",
  absent: "The candidate did not reproduce the target signature.",
  timeout: "The oracle exceeded its time limit.",
  execution_error: "The oracle could not complete its trial.",
  inconclusive: "The oracle result was inconclusive."
};

function element                       (id        )    {
  const match = document.getElementById(id);
  if (!match) throw new Error("Missing UI element: " + id);
  return match     ;
}

function render(recording           , report        ) {
  const metrics = element("metrics");
  metrics.replaceChildren();
  for (const [label, value] of [["Retained events", report.input_units + " → " + report.output_units],
    ["Oracle trials", report.stats.oracle_executions], ["Invalid candidates", report.stats.invalid], ["Cache hits", report.stats.cache_hits]]) {
    const cell = document.createElement("div");
    cell.className = "metric";
    const number = document.createElement("strong");
    number.textContent = String(value);
    const caption = document.createElement("span");
    caption.textContent = String(label);
    cell.append(number, caption);
    metrics.append(cell);
  }

  const timeline = element("timeline");
  timeline.replaceChildren();
  const buttons                      = [];

  function show(index        ) {
    const step = report.steps[index];
    const retained = new Set(step.retained_ids);
    buttons.forEach((button, position) => button.setAttribute("aria-pressed", String(position === index)));
    const list = element("events");
    list.replaceChildren();
    recording.events.forEach((event, position) => {
      const row = document.createElement("li");
      row.classList.toggle("kept", retained.has(position));
      const id = document.createElement("span");
      id.textContent = event.id;
      const needs = document.createElement("span");
      needs.textContent = event.requires?.length ? "requires " + event.requires.join(", ") : "independent";
      row.append(id, needs);
      list.append(row);
    });
    element("detail").textContent = step.units + " events · " + step.bytes + " bytes. " +
      reasons[step.outcome] + (step.accepted ? " This candidate became the next working input." : "") +
      (step.cached ? " The oracle outcome came from the cache." : "");
  }

  report.steps.forEach((step, index) => {
    const button = document.createElement("button");
    button.type = "button";
    for (const part of [String(index + 1), step.phase, step.accepted ? "accepted" : step.outcome]) {
      const label = document.createElement("span");
      label.textContent = part;
      button.append(label);
    }
    button.addEventListener("click", () => show(index));
    buttons.push(button);
    timeline.append(button);
  });
  show(0);
}

try {
  const response = await fetch("recording.json");
  if (!response.ok) throw new Error("Recording unavailable.");
  const recording            = await response.json();
  const selector = element                   ("strategy");
  recording.reports.forEach((report, index) => selector.add(new Option(labels[report.strategy], String(index))));
  selector.addEventListener("change", () => render(recording, recording.reports[Number(selector.value)]));
  render(recording, recording.reports[0]);
  element("status").hidden = true;
  element("experiment").hidden = false;
} catch {
  element("status").textContent = "The recording could not be loaded. Open the published lab or serve the docs directory over HTTP.";
}
