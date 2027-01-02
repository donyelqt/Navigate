package org.navigate.app

import android.app.Activity
import android.os.Bundle
import android.os.Environment
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import uniffi.navigate_ffi.scanFolder
import java.io.File

class MainActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val status = TextView(this).apply {
            text = "Navigate Android spike\nready"
            textSize = 18f
        }
        val scan = Button(this).apply { text = "Scan test folder" }
        scan.setOnClickListener {
            val root = File(Environment.getExternalStorageDirectory(), "Download/navtest")
            try {
                val result = scanFolder(root.absolutePath)
                status.text = "scanned ${result.files} files (complete=${result.complete})"
            } catch (error: Exception) {
                status.text = "scan error: ${error.message}"
            }
        }
        val layout = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(48, 96, 48, 48)
            addView(status)
            addView(scan)
        }
        setContentView(layout)
    }
}
