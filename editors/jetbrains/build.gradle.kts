import groovy.json.JsonOutput
import groovy.json.JsonSlurper
import org.jetbrains.intellij.platform.gradle.IntelliJPlatformType
import org.jetbrains.intellij.platform.gradle.TestFrameworkType
import org.jetbrains.intellij.platform.gradle.tasks.PrepareSandboxTask

plugins {
    id("java")
    id("org.jetbrains.intellij.platform") version "2.20.1"
}

group = "io.github.abhishekkundu25"
version = providers.gradleProperty("pluginVersion").get()

java {
    toolchain { languageVersion = JavaLanguageVersion.of(21) }
}

repositories {
    mavenCentral()
    intellijPlatform { defaultRepositories() }
}

dependencies {
    intellijPlatform {
        intellijIdeaCommunity(providers.gradleProperty("platformVersion"))
        plugin("com.redhat.devtools.lsp4ij", providers.gradleProperty("lsp4ijVersion").get())
        bundledPlugin("org.jetbrains.plugins.textmate")
        testFramework(TestFrameworkType.Platform)
        pluginVerifier()
    }
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.opentest4j:opentest4j:1.3.0")
}

intellijPlatform {
    pluginConfiguration {
        version = providers.gradleProperty("pluginVersion")
        ideaVersion {
            sinceBuild = providers.gradleProperty("sinceBuild")
            untilBuild = provider { null }
        }
        changeNotes = provider {
            // The section of CHANGELOG.md for this version, as plain paragraphs, and
            // a link to all of it. The Marketplace refuses notes of more than 65,535
            // characters: only the first whole paragraphs and list items, 10,000 in all.
            val v = providers.gradleProperty("pluginVersion").get()
            val lines = rootDir.resolve("../../CHANGELOG.md").readLines()
            val start = lines.indexOfFirst { it.startsWith("## $v ") }
            var length = 0
            if (start < 0) "" else lines.drop(start + 1).takeWhile { !it.startsWith("## ") }
                .joinToString("\n").trim().split(Regex("\n(?=- |\n)"))
                .takeWhile { length += it.length + 1; length <= 10_000 }.joinToString("\n")
                .let { "<pre>" + it.replace("&", "&amp;").replace("<", "&lt;") + "</pre>" } +
                "<p><a href=\"https://github.com/abhishekkundu25/turtle-lsp/releases/tag/v$v\">All changes in $v</a></p>"
        }
    }
    pluginVerification {
        ides {
            // The oldest build the plugin supports, and the newest release: from
            // 2025.3 IntelliJ IDEA is one product, with no Community download.
            create(IntelliJPlatformType.IntellijIdeaCommunity, providers.gradleProperty("platformVersion").get())
            create(IntelliJPlatformType.IntellijIdea, "2026.3.1")
        }
    }
    publishing {
        token = providers.environmentVariable("JETBRAINS_MARKETPLACE_TOKEN")
    }
}

// The TextMate bundle: the VS Code extension's grammars and language
// configurations, under a package.json that lists only those. One copy of the
// grammars, in editors/vscode.
val vscode = layout.projectDirectory.dir("../vscode")
val textmate = layout.buildDirectory.dir("textmate/turtle-lsp")
val textmateBundle = tasks.register("textmateBundle") {
    // Plain values, not the script's: the configuration cache keeps them.
    val pkg = vscode.file("package.json").asFile
    val syntaxes = vscode.dir("syntaxes").asFile
    val configs = vscode.asFileTree.matching { include("*language-configuration.json") }
    val outDir = textmate
    inputs.file(pkg)
    inputs.dir(syntaxes)
    inputs.files(configs)
    outputs.dir(outDir)
    doLast {
        val out = outDir.get().asFile
        out.deleteRecursively()
        @Suppress("UNCHECKED_CAST")
        val manifest = JsonSlurper().parse(pkg) as Map<String, Any?>
        @Suppress("UNCHECKED_CAST")
        val contributes = manifest["contributes"] as Map<String, Any?>
        // OWL/XML (.owx) is associated with xml via configurationDefaults in VS Code,
        // and IntelliJ's bundled xml TextMate grammar lists .rdf and .owl but not .owx.
        // Delegate .owx to text.xml here so it gets XML colours like .rdf and .owl.
        @Suppress("UNCHECKED_CAST")
        val languages = (contributes["languages"] as List<Any?>) + listOf(
            mapOf(
                "id" to "owx",
                "aliases" to listOf("OWL/XML", "owx"),
                "extensions" to listOf(".owx"),
            )
        )
        @Suppress("UNCHECKED_CAST")
        val grammars = (contributes["grammars"] as List<Any?>) + listOf(
            mapOf(
                "language" to "owx",
                "scopeName" to "text.xml.owx",
                "path" to "./syntaxes/owx.tmLanguage.json",
            )
        )
        val bundle = mapOf(
            "name" to "turtle-lsp",
            "displayName" to "RDF and SPARQL",
            "version" to manifest["version"],
            "contributes" to mapOf(
                "languages" to languages,
                "grammars" to grammars,
            ),
        )
        out.mkdirs()
        out.resolve("package.json").writeText(JsonOutput.prettyPrint(JsonOutput.toJson(bundle)))
        syntaxes.copyRecursively(out.resolve("syntaxes"))
        out.resolve("syntaxes/owx.tmLanguage.json").writeText(
            JsonOutput.prettyPrint(
                JsonOutput.toJson(
                    mapOf(
                        "name" to "OWL/XML",
                        "scopeName" to "text.xml.owx",
                        "fileTypes" to listOf("owx"),
                        "patterns" to listOf(mapOf("include" to "text.xml")),
                    )
                )
            )
        )
        configs.files.forEach { it.copyTo(out.resolve(it.name)) }
    }
}

// The Query Results page: the VS Code extension's view and styles, as class
// path resources the JCEF panel reads. One copy, in editors/vscode/src.
val queryResults = layout.buildDirectory.dir("generated/query-results")
val queryResultsPage = tasks.register<Copy>("queryResultsPage") {
    from(vscode.dir("src")) { include("query-results-view.js", "query-results.css") }
    into(queryResults.map { it.dir("query-results") })
}
sourceSets.main { resources.srcDir(queryResultsPage.map { queryResults.get() }) }

val serverDir = providers.gradleProperty("serverDir").orElse("")
// This machine's folder under server/, named as ServerLocator.platform names
// it, and the server's file name there (test/release-targets.test.mjs holds
// both to test/fixtures/release-targets.json).
val hostPlatform = run {
    val os = System.getProperty("os.name").lowercase()
    val arch = System.getProperty("os.arch")
    val o = when {
        os.startsWith("mac") -> "darwin"
        os.startsWith("windows") -> "win32"
        else -> "linux"
    }
    "$o-" + (if (arch == "aarch64" || arch == "arm64") "arm64" else "x64")
}
val hostExe = if (hostPlatform.startsWith("win32")) "turtle-lsp.exe" else "turtle-lsp"
// The server the tests start: the one this repository builds, or -PtestServer.
val testServer = providers.gradleProperty("testServer")
    .orElse(rootDir.resolve("../../target/release/$hostExe").absolutePath)

tasks {
    // Every sandbox (buildPlugin's, runIde's, the tests') gets the grammars,
    // and the servers when -PserverDir names a folder of <platform>/turtle-lsp.
    withType<PrepareSandboxTask>().configureEach {
        dependsOn(textmateBundle)
        from(textmate) { into(pluginName.map { "$it/textmate/turtle-lsp" }) }
        val dir = serverDir.get()
        if (dir.isNotBlank()) {
            from(dir) {
                into(pluginName.map { "$it/server" })
                filePermissions { unix("rwxr-xr-x") }
            }
        }
    }
    // The tests' sandbox bundles the test server for this machine, so a test
    // with no configured path starts it as an installed plugin would.
    prepareTestSandbox {
        // Plain values, not the script's: the configuration cache keeps them.
        val platform = hostPlatform
        val exe = hostExe
        from(testServer) {
            into(pluginName.map { "$it/server/$platform" })
            rename { exe }
            filePermissions { unix("rwxr-xr-x") }
        }
    }
    buildPlugin {
        // Since Gradle 9 an archive gets fixed permissions; the servers must
        // keep the executable bit that prepareSandbox gives them.
        useFileSystemPermissions()
    }
    val testCacheDir = layout.buildDirectory.dir("tmp/turtle-lsp-cache")
    test {
        // A failure in full, with its causes and stack: CI keeps no test reports.
        testLogging { exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL }
        systemProperty("turtle.lsp.test.server", testServer.get())
        // The release's archive targets, which ServerLocatorTest holds ServerLocator to.
        val releaseTargets = rootDir.resolve("../../test/fixtures/release-targets.json")
        inputs.file(releaseTargets)
        systemProperty("turtle.lsp.release.targets", releaseTargets.absolutePath)
        // Background tasks stay in the background, as in the IDE. In test mode the
        // platform runs them on the calling thread: LSP4IJ's task for the
        // server's $/progress then holds the message reader until the test ends.
        systemProperty("intellij.progress.task.ignoreHeadless", "true")
        // Isolate the server cache and allow loopback listeners for fetch-import tests.
        environment("TURTLE_LSP_CACHE_DIR", testCacheDir.get().asFile.absolutePath)
        environment("TURTLE_LSP_ALLOW_PRIVATE_HOSTS", "1")
    }
}
