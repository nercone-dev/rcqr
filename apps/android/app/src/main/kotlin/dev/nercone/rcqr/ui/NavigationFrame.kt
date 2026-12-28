package dev.nercone.rcqr.ui

import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.adaptive.currentWindowAdaptiveInfoV2
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteItem
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteScaffold
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteScaffoldDefaults
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteType
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp

/** The navigation, below the content of narrow windows, and beside that of wide ones and of low ones, which lack height. */
@Composable
fun NavigationFrame(
    destination: Destination,
    onSelect: (Destination) -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val window: DpSize = LocalWindowInfo.current.containerDpSize
    val isLow: Boolean = window.height < LOW && window.width > window.height
    val type: NavigationSuiteType = if (isLow) {
        NavigationSuiteType.WideNavigationRailCollapsed
    } else {
        NavigationSuiteScaffoldDefaults.navigationSuiteType(currentWindowAdaptiveInfoV2())
    }
    NavigationSuiteScaffold(
        navigationItems = {
            for (item in Destination.entries) {
                val isSelected: Boolean = item == destination
                NavigationSuiteItem(
                    selected = isSelected,
                    onClick = { onSelect(item) },
                    icon = {
                        Icon(painterResource(if (isSelected) item.selectedIcon else item.icon), contentDescription = null)
                    },
                    label = { Text(stringResource(item.label)) },
                    navigationSuiteType = type,
                )
            }
        },
        modifier = modifier,
        navigationSuiteType = type,
        content = content,
    )
}

/** The height below which Material Design calls a window compact. */
private val LOW: Dp = 480.dp
