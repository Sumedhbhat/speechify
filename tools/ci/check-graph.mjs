import { cargoPackages, graphProblems, moonProjects } from "./architecture.mjs";

const projects = moonProjects();
const packages = cargoPackages();
const problems = graphProblems(projects, packages);
if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(
  `moon's project graph matches Cargo for ${packages.length} crates, and all ${projects.length} projects keep to their allowed dependencies.`,
);
