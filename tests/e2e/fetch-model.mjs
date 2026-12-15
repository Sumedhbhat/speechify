import { createHash } from "node:crypto"
import { createReadStream, existsSync } from "node:fs"
import { mkdir, readFile, rename, writeFile } from "node:fs/promises"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

const here = dirname(fileURLToPath(import.meta.url))
const model = JSON.parse(await readFile(join(here, "model.json"), "utf8"))

const target = join(here, "..", "..", ".build", "models", model.file)

const sha256 = (path) =>
  new Promise((resolve, reject) => {
    const hash = createHash("sha256")
    createReadStream(path)
      .on("data", (chunk) => hash.update(chunk))
      .on("end", () => resolve(hash.digest("hex")))
      .on("error", reject)
  })

const download = async () => {
  const response = await fetch(model.url)
  if (!response.ok) throw new Error(`${model.url}: ${response.status} ${response.statusText}`)
  const partial = `${target}.partial`
  await writeFile(partial, response.body)
  const actual = await sha256(partial)
  if (actual !== model.sha256) throw new Error(`${model.file}: expected sha256 ${model.sha256}, got ${actual}`)
  await rename(partial, target)
}

await mkdir(dirname(target), { recursive: true })
if (existsSync(target) && (await sha256(target)) === model.sha256) {
  console.log(`${model.file} is up to date`)
} else {
  console.log(`downloading ${model.file}`)
  await download()
}
