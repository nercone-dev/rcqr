package dev.nercone.rcqr.ui.saved

import android.text.format.DateUtils
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.nercone.rcqr.R
import dev.nercone.rcqr.data.LibraryState
import dev.nercone.rcqr.data.SavedCode
import dev.nercone.rcqr.ui.common.Explanation
import dev.nercone.rcqr.ui.common.IconAction
import dev.nercone.rcqr.ui.common.LARGE_FONT
import dev.nercone.rcqr.ui.common.SymbolPreview
import dev.nercone.rcqr.ui.common.VisibleText

/** The codes that were saved, the newest first. */
@Composable
fun SavedScreen(
    model: SavedViewModel,
    onOpen: (SavedCode) -> Unit,
    contentPadding: PaddingValues,
    modifier: Modifier = Modifier,
) {
    val state: LibraryState by model.state.collectAsStateWithLifecycle()
    val problem: Int? = when (state) {
        LibraryState.Unreadable -> R.string.saved_unreadable
        LibraryState.Newer -> R.string.saved_newer
        else -> null
    }
    val fill: Modifier = modifier.fillMaxSize().padding(contentPadding)
    val codes: List<SavedCode> = (state as? LibraryState.Loaded)?.contents?.codes.orEmpty()
    if (problem != null) {
        Explanation(R.drawable.ic_warning, stringResource(R.string.saved_problem), stringResource(problem), fill) {
            if (state == LibraryState.Unreadable) {
                Button(onClick = model::load) { Text(stringResource(R.string.retry)) }
            }
        }
        return
    }
    if (codes.isEmpty()) {
        // Nothing is said about it before it is known.
        if (state is LibraryState.Loaded) {
            val title: String = stringResource(R.string.saved_empty_title)
            Explanation(R.drawable.ic_bookmark, title, stringResource(R.string.saved_empty), fill)
        }
        return
    }
    val direction = LocalLayoutDirection.current
    LazyVerticalGrid(
        columns = GridCells.Adaptive(minSize = 320.dp),
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(
            start = contentPadding.calculateStartPadding(direction) + 16.dp,
            top = contentPadding.calculateTopPadding() + 8.dp,
            end = contentPadding.calculateEndPadding(direction) + 16.dp,
            bottom = contentPadding.calculateBottomPadding() + 16.dp,
        ),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(codes, key = SavedCode::id) { code ->
            SavedItem(code, onOpen = { onOpen(code) }, onDelete = { model.delete(code) }, Modifier.animateItem())
        }
    }
}

@Composable
private fun SavedItem(code: SavedCode, onOpen: () -> Unit, onDelete: () -> Unit, modifier: Modifier = Modifier) {
    val open: Modifier =
        Modifier.clickable(onClickLabel = stringResource(R.string.saved_open), onClick = onOpen).padding(12.dp)
    val picture: @Composable () -> Unit = {
        SymbolPreview(
            text = code.text,
            palette = code.palette,
            level = code.errorCorrection,
            modifier = Modifier.size(72.dp).clip(MaterialTheme.shapes.medium),
        )
    }
    val delete: @Composable () -> Unit = {
        IconAction(R.drawable.ic_delete, stringResource(R.string.delete), onClick = onDelete)
    }
    Surface(modifier, shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.surfaceContainer) {
        // Beside the picture there is no room for large letters.
        if (LocalDensity.current.fontScale >= LARGE_FONT) {
            Column(open.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    picture()
                    delete()
                }
                Description(code)
            }
        } else {
            Row(
                modifier = open,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                picture()
                Description(code, Modifier.weight(1f))
                delete()
            }
        }
    }
}

@Composable
private fun Description(code: SavedCode, modifier: Modifier = Modifier) {
    Column(modifier) {
        Text(
            text = VisibleText.of(code.text),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.bodyLarge,
        )
        for (line in listOf(date(code.date), stringResource(R.string.error_correction_level, code.errorCorrection.name))) {
            Text(
                text = line,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}

/** Date and time as the language and the settings of the device have them. */
@Composable
private fun date(milliseconds: Long): String {
    val flags: Int = DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_YEAR or DateUtils.FORMAT_SHOW_TIME or
        DateUtils.FORMAT_ABBREV_MONTH
    return DateUtils.formatDateTime(LocalContext.current, milliseconds, flags)
}
