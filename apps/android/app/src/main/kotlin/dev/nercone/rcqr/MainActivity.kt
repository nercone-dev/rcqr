package dev.nercone.rcqr

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import dev.nercone.rcqr.ui.RCQRApp
import dev.nercone.rcqr.ui.theme.RCQRTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val application: RCQRApplication = application as RCQRApplication
        setContent {
            RCQRTheme { RCQRApp(application.messages) }
        }
    }
}
