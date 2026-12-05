package com.hyprspace.android

import com.hyprspace.android.model.excerpt
import com.hyprspace.android.model.pickedUp
import com.hyprspace.android.model.withReply
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RepliesTest {
    @Test
    fun aReplyIsQuotedOnTopAsTheDesktopDoesIt() {
        assertEquals("> Fixed it\n>\n> Next\n\nok", withReply("Fixed it\n\nNext", "ok"))
        assertEquals("hi", withReply(null, "hi"))
        assertEquals("Fixed it code in src/a.rs.", excerpt("## Fixed it\n```\ncode\n```\n- in `src/a.rs`."))
    }

    @Test
    fun aLongReplyIsCutAtAWord() {
        val long = (1..80).joinToString(" ") { "word$it" }
        val cut = excerpt(long)
        assertTrue(cut.endsWith("…"))
        assertTrue(cut.length <= 201)
        assertTrue(long.startsWith(cut.removeSuffix("…") + " "))
    }

    @Test
    fun onlyTheDesktopsPickUpsFold() {
        assertEquals("Picked up after HyprSpace updated", pickedUp("HyprSpace closed before your last run finished. It restarted to install an update. Continue where you left off."))
        assertEquals("Picked up after HyprSpace restarted", pickedUp("HyprSpace closed before your last run finished. Continue where you left off."))
        assertEquals("Picked up after HyprSpace updated", pickedUp("HyprSpace restarted to install an update while you were working. Continue."))
        assertNull(pickedUp("HyprSpace closed? Why did it close"))
    }
}
