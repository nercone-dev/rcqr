package dev.nercone.rcqr.ui.common

import android.content.res.Resources
import androidx.activity.compose.BackHandler
import androidx.annotation.RawRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The licenses of the libraries in the application. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LicensesScreen(onClose: () -> Unit, modifier: Modifier = Modifier) {
    BackHandler(onBack = onClose)
    val android: List<String> = paragraphs(R.raw.android_licenses)
    val rust: List<String> = paragraphs(R.raw.acknowledgements)
    Scaffold(
        modifier = modifier,
        contentWindowInsets = WindowInsets.safeDrawing,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.licenses)) },
                navigationIcon = { IconAction(R.drawable.ic_arrow_back, stringResource(R.string.back), onClick = onClose) },
            )
        },
    ) { padding ->
        val direction = LocalLayoutDirection.current
        LazyColumn(
            contentPadding = PaddingValues(
                start = padding.calculateStartPadding(direction) + 16.dp,
                top = padding.calculateTopPadding(),
                end = padding.calculateEndPadding(direction) + 16.dp,
                bottom = padding.calculateBottomPadding() + 16.dp,
            ),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            section(R.string.licenses_android, android)
            section(R.string.licenses_rust, rust)
        }
    }
}

private fun LazyListScope.section(title: Int, paragraphs: List<String>) {
    item {
        Text(
            text = stringResource(title),
            modifier = Modifier.semantics { heading() },
            style = MaterialTheme.typography.titleLarge,
        )
    }
    items(paragraphs) { Text(it, style = MaterialTheme.typography.bodySmall) }
}

@Composable
private fun paragraphs(@RawRes text: Int): List<String> {
    val resources: Resources = LocalResources.current
    val paragraphs: List<String> by produceState(emptyList(), text) {
        value = withContext(Dispatchers.IO) {
            val all: String = resources.openRawResource(text).use { it.readBytes().decodeToString() }
            all.split(Regex("\n{2,}")).filter(String::isNotBlank).map(::reflow)
        }
    }
    return paragraphs
}

/** A paragraph without the indentation and line breaks that suit a terminal. Lines that end early stay lines. */
private fun reflow(paragraph: String): String = buildString {
    val lines: List<String> = paragraph.trim('\n').lines()
    lines.forEachIndexed { i, line ->
        append(line.trim())
        val goesOn: Boolean = line.length >= WRAPPED && lines.getOrNull(i + 1)?.startsWith("Copyright") == false
        append(if (goesOn) ' ' else '\n')
    }
}.trim()

/** Licenses are wrapped at some 70 to 80 characters. */
private const val WRAPPED = 60
