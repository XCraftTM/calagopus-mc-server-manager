plugins {
    java
    id("com.gradleup.shadow") version "9.2.2"
}

group = "dev.xcrafttm.mcmanager"
// keep in sync with the extension's Cargo.toml version
version = providers.fileContents(layout.projectDirectory.file("../Cargo.toml")).asText.map { toml ->
    Regex("""(?m)^version\s*=\s*"([^"]+)"""").find(toml)?.groupValues?.get(1) ?: "0.0.0"
}.get()

repositories {
    mavenCentral()
    maven("https://repo.papermc.io/repository/maven-public/")
    maven("https://hub.spigotmc.org/nexus/content/repositories/snapshots/")
    maven("https://central.sonatype.com/repository/maven-snapshots/")
    maven("https://repo.codemc.io/repository/maven-public/")
}

/*
 * One jar for every server from 1.8.8 to the newest:
 * - main (common + Bukkit) is Java 8 bytecode, compiled against a recent Paper API; anything newer
 *   than 1.8.8 is only reached through version checks or reflection (see `compatCheck`)
 * - velocity is Java 17 (Velocity 3 itself needs 17), bungee (BungeeCord, Waterfall) Java 8
 * - Gson is bundled (1.8 ships Gson 2.2.4), Item-NBT-API reads item NBT on servers without Paper's
 *   item serialization, junixsocket opens the panel's unix socket on Java < 16
 */
val velocity: SourceSet by sourceSets.creating
val bungee: SourceSet by sourceSets.creating

java {
    // the APIs we compile against are newer than the Java 8 we target; they are compile-only
    disableAutoTargetJvm()
}

val legacyApi: Configuration by configurations.creating

dependencies {
    compileOnly("io.papermc.paper:paper-api:1.20.1-R0.1-SNAPSHOT")
    implementation("com.google.code.gson:gson:2.14.0")
    implementation("de.tr7zw:item-nbt-api:2.16.1")
    implementation("com.kohlschutter.junixsocket:junixsocket-core:2.11.1")

    "velocityCompileOnly"("com.velocitypowered:velocity-api:3.3.0-SNAPSHOT")
    "velocityImplementation"(sourceSets.main.get().output)
    "velocityImplementation"("com.google.code.gson:gson:2.14.0")

    "bungeeCompileOnly"("net.md-5:bungeecord-api:1.21-R0.1-SNAPSHOT")
    "bungeeImplementation"(sourceSets.main.get().output)
    "bungeeImplementation"("com.google.code.gson:gson:2.14.0")

    legacyApi("org.spigotmc:spigot-api:1.8.8-R0.1-SNAPSHOT") {
        isTransitive = false
    }
    legacyApi("net.md-5:bungeecord-chat:1.8-SNAPSHOT") {
        isTransitive = false
    }
}

tasks.withType<JavaCompile>().configureEach {
    options.encoding = "UTF-8"
    // velocity-plugin.json is written by hand, no annotation processing needed
    options.compilerArgs.addAll(listOf("-proc:none", "-Xlint:-options"))
}
tasks.compileJava {
    options.release.set(8)
}
tasks.named<JavaCompile>("compileVelocityJava") {
    options.release.set(17)
}
tasks.named<JavaCompile>("compileBungeeJava") {
    options.release.set(8)
}

/*
 * Compiles the Bukkit code again against the 1.8.8 API: everything outside `bukkit/modern` must
 * exist there. The classes in `bukkit/modern` (only called after a version check) come from the
 * real compile instead.
 */
val compatCheck by tasks.registering(JavaCompile::class) {
    dependsOn(tasks.compileJava)
    source = fileTree("src/main/java") { exclude("dev/xcrafttm/mcmanager/bukkit/modern/**") }
    val modern = layout.buildDirectory.dir("compat/modern")
    doFirst {
        project.copy {
            from(tasks.compileJava.get().destinationDirectory) { include("dev/xcrafttm/mcmanager/bukkit/modern/**") }
            into(modern)
        }
    }
    classpath = legacyApi + files(modern) + configurations.runtimeClasspath.get()
    destinationDirectory.set(layout.buildDirectory.dir("compat/classes"))
    options.release.set(8)
}
tasks.check {
    dependsOn(compatCheck)
}

tasks.processResources {
    val v = project.version.toString()
    inputs.property("version", v)
    filesMatching(listOf("plugin.yml", "bungee.yml", "velocity-plugin.json")) {
        expand("version" to v)
    }
}

tasks.shadowJar {
    archiveFileName.set("CalagopusMcManager.jar")
    from(velocity.output)
    from(bungee.output)
    configurations = listOf(project.configurations.runtimeClasspath.get())
    relocate("com.google.gson", "dev.xcrafttm.mcmanager.lib.gson")
    relocate("de.tr7zw.changeme.nbtapi", "dev.xcrafttm.mcmanager.lib.nbtapi")
    // junixsocket keeps its package: its native library binds to the class names. It only runs on
    // Java 8–15 (newer Java has unix sockets built in), so its Java 8 classes are enough, and the
    // panel's nodes are x86_64 or aarch64 Linux
    exclude("META-INF/versions/**", "META-INF/native-image/**")
    exclude { e -> e.path.startsWith("lib/") && !e.path.startsWith("lib/amd64-Linux-") && !e.path.startsWith("lib/aarch64-Linux-") && e.path != "lib/" }
    // (junixsocket finds its native library through its own pom.properties)
    exclude { e -> e.path.startsWith("META-INF/maven/") && !e.path.startsWith("META-INF/maven/com.kohlschutter.junixsocket/") }
    exclude("com/google/errorprone/**", "META-INF/*.SF", "META-INF/*.DSA", "META-INF/*.RSA", "module-info.class")
    mergeServiceFiles()
}

tasks.jar {
    enabled = false
}
tasks.assemble {
    dependsOn(tasks.shadowJar)
}

// copies the jar into the extension so the panel can install it into servers
tasks.register<Copy>("bundle") {
    dependsOn(tasks.shadowJar, compatCheck)
    from(tasks.shadowJar.flatMap { it.archiveFile })
    into(layout.projectDirectory.dir("../src/assets"))
}
