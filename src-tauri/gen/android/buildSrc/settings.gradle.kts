pluginManagement {
    repositories {
        google()
        // buildSrc resolves the kotlin-dsl plugin and its Kotlin dependencies
        // separately from the main build. Use the same Maven Central mirror
        // so the shared GitHub runner IP is not throttled by repo.maven.apache.org.
        maven { url = uri("https://maven-central.storage-download.googleapis.com/maven2/") }
        gradlePluginPortal()
        mavenCentral()
    }
}
