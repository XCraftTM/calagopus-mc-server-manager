plugins {
    java
}

group = "dev.xcrafttm.mcmanager"
// keep in sync with the extension's Cargo.toml version
version = providers.fileContents(layout.projectDirectory.file("../Cargo.toml")).asText.map { toml ->
    Regex("""(?m)^version\s*=\s*"([^"]+)"""").find(toml)?.groupValues?.get(1) ?: "0.0.0"
}.get()

repositories {
    mavenCentral()
    maven("https://repo.papermc.io/repository/maven-public/")
}

dependencies {
    // oldest APIs we support: Paper 1.20.1 (works on Spigot, Paper, Purpur, Folia, ... 1.18+ at runtime)
    compileOnly("io.papermc.paper:paper-api:1.20.1-R0.1-SNAPSHOT")
    compileOnly("com.velocitypowered:velocity-api:3.3.0-SNAPSHOT")
}

tasks.withType<JavaCompile>().configureEach {
    options.encoding = "UTF-8"
    options.release.set(17)
    // velocity-plugin.json is written by hand, no annotation processing needed
    options.compilerArgs.add("-proc:none")
}

tasks.processResources {
    val v = project.version.toString()
    inputs.property("version", v)
    filesMatching(listOf("plugin.yml", "velocity-plugin.json")) {
        expand("version" to v)
    }
}

tasks.jar {
    archiveFileName.set("CalagopusMcManager.jar")
}

// copies the jar into the extension so the panel can install it into servers
tasks.register<Copy>("bundle") {
    dependsOn(tasks.jar)
    from(tasks.jar.flatMap { it.archiveFile })
    into(layout.projectDirectory.dir("../src/assets"))
}
