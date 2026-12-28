package dev.nercone.rcqr

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PrivacyTest {
    /** Libraries can add permissions. None may, above all not that to use the network. */
    @Test
    fun onlyTheCameraIsAskedFor() {
        val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
        val info: PackageInfo =
            context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
        // Those that only this application can have protect its own receivers.
        val foreign: List<String> = info.requestedPermissions.orEmpty().filterNot { it.startsWith(context.packageName) }
        assertEquals(listOf(android.Manifest.permission.CAMERA), foreign)
    }
}
